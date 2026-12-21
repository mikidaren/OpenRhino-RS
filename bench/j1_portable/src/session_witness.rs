use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};

fn p(a: [f64; 2]) -> Vec3 {
    Vec3::new(a[0], a[1], 0.)
}
fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: EntityIdV2(id.into()),
        curve: Curve3D::Line {
            start: p(a),
            end: p(b),
        },
    }
}
fn circle(id: &str, c: [f64; 2], radius: f64) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: EntityIdV2(id.into()),
        curve: Curve3D::Circle {
            frame: Plane {
                origin: p(c),
                ..Plane::xy()
            },
            radius,
        },
    }
}
fn snapshot(s: &KernelSessionV2) -> Value {
    let m = s
        .entities()
        .map(|(id, e)| (id.0.clone(), serde_json::to_value(e).unwrap()))
        .collect::<serde_json::Map<_, _>>();
    json!(m)
}
fn chart() -> Value {
    json!({"origin":p([0.,0.]),"x_axis":Vec3::unit_x(),"y_axis":Vec3::unit_y(),"normal":Vec3::unit_z()})
}
fn command(mut op: Value) -> Cmd {
    op["chart"] = chart();
    let wire = json!({"type":"curve_edit","edits":[op]});
    let cmd: Cmd = serde_json::from_value(wire.clone()).unwrap();
    assert!(cmd.is_mutating());
    assert_eq!(serde_json::to_value(&cmd).unwrap(), wire);
    cmd
}
fn execute(s: &mut KernelSessionV2, op: Value) -> Value {
    let prior = snapshot(s);
    s.execute(command(op)).unwrap();
    let next = snapshot(s);
    assert_ne!(prior, next);
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("j1-cold", &checkpoint).unwrap();
    assert_eq!(snapshot(&cold), next);
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), prior);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), next);
    json!({"checkpoint":checkpoint,"entities":next,"cold_undo_redo_verified":true})
}
fn refuse(s: &mut KernelSessionV2, op: Value) -> Value {
    let before = s.export_checkpoint_json().unwrap();
    let e = s.execute(command(op)).unwrap_err();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    json!({"error":format!("{e:?}"),"checkpoint_unchanged":true})
}
pub fn run() -> Value {
    let mut s = KernelSessionV2::new("j1-portable").unwrap();
    let mut entities = vec![
        line("target", [0., 0.], [8., 0.]),
        line("target-neg", [0., 0.], [8., 0.]),
        line("c2", [2., -2.], [2., 2.]),
        line("c6", [6., -2.], [6., 2.]),
        line("c10", [10., -2.], [10., 2.]),
        line("a", [0., 0.], [3., 0.]),
        line("b", [4., 1.], [4., 5.]),
        line("ca", [0., 0.], [3., 0.]),
        line("cb", [4., 1.], [4., 5.]),
        line("ja", [0., 0.], [4., 0.]),
        line("jb", [4., 3.], [4., 0.]),
        circle("outer", [0., 0.], 5.),
        circle("inner", [1., 0.], 2.),
    ];
    let points = [[0., 0.], [8., 0.], [8., 6.], [0., 6.]];
    for i in 0..4 {
        entities.push(line(&format!("r{i}"), points[i], points[(i + 1) % 4]));
    }
    s.import_entities_atomic_at(0, entities).unwrap();
    let ids = |prefix: &str, n: usize| (0..n).map(|i| format!("{prefix}{i}")).collect::<Vec<_>>();
    let mut o = serde_json::Map::new();
    let r = ids("r", 4);
    for (name, op) in [
        (
            "offset-both",
            json!({"operation":"offset_chain_2d","pieces":r,"results":ids("off",12),"closed":true,"distance":1.,"corner":"round","both_sides":true}),
        ),
        (
            "through",
            json!({"operation":"offset_through_point_2d","pieces":["target"],"results":["through"],"closed":false,"point":[2.,-3.],"corner":"sharp"}),
        ),
        (
            "split",
            json!({"operation":"split_by_cutters_2d","curve":"target","cutters":["c2","c6"],"results":ids("split",3)}),
        ),
        (
            "trim",
            json!({"operation":"trim_by_cutters_2d","curve":"target","cutters":["c2","c6"],"results":ids("trim",2),"remove_at_chart_parameter":0.5}),
        ),
        (
            "extend",
            json!({"operation":"extend_2d","curve":"target","cutters":["c10"],"end":"end","mode":"line","distance":null}),
        ),
        (
            "room",
            json!({"operation":"room_regions_2d","rings":["outer","inner"],"results":[{"outer":"room","holes":["void"]}]}),
        ),
        (
            "fillet",
            json!({"operation":"fillet_2d_directed","incoming":"a","outgoing":"b","connector":"fillet","extend":true,"radius":0.5}),
        ),
        (
            "chamfer",
            json!({"operation":"chamfer_2d_directed","incoming":"ca","outgoing":"cb","connector":"chamfer","extend":true,"first_setback":0.5,"second_setback":1.}),
        ),
        (
            "join",
            json!({"operation":"join_curves_oriented","pieces":["ja","jb"],"result":"joined","closed":false,"allow_reverse":true,"tolerance":0.}),
        ),
        (
            "fillet-corners",
            json!({"operation":"fillet_corners_2d","pieces":r,"results":ids("fc",8),"closed":true,"radius":1.}),
        ),
    ] {
        o.insert(name.into(), execute(&mut s, op));
    }
    o.insert("wrong-count".into(),refuse(&mut s,json!({"operation":"offset_chain_2d","pieces":r,"results":["single"],"closed":true,"distance":1.,"corner":"round","both_sides":true})));
    o.insert("ambiguous-trim".into(),refuse(&mut s,json!({"operation":"trim_by_cutters_2d","curve":"target-neg","cutters":["c2","c6"],"results":["bad0","bad1"],"remove_at_chart_parameter":0.25})));
    json!(o)
}
