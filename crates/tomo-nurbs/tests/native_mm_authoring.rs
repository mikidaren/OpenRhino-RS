use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2, KernelReplyV2},
    measure::measure,
    session::KernelSessionV2,
};

fn edit(session: &mut KernelSessionV2, wire: Value) -> KernelReplyV2 {
    let command: KernelCommandV2 =
        serde_json::from_str(&wire.to_string()).expect("accept whole-millimetre command");
    assert!(command.is_mutating());
    assert_eq!(serde_json::to_value(&command).unwrap(), wire);
    session.execute(command).unwrap()
}

fn grid_box(id: &str, origin: [i64; 3]) -> Value {
    json!({"type":"box_mm", "id": id, "origin_mm": origin, "size_mm":[150, 600, 3001]})
}

fn metre_box(id: &str, x: f64) -> Value {
    json!({"type":"box", "id": id, "width": 0.15, "depth": 0.6, "height":3.001,
        "placement":{"origin":{"x":x,"y":0.0,"z":0.0},"x_axis":{"x":1.0,"y":0.0,"z":0.0},
                     "y_axis":{"x":0.0,"y":1.0,"z":0.0},"normal":{"x":0.0,"y":0.0,"z":1.0}}})
}

fn grid_move(id: &str, delta: [i64; 3]) -> Value {
    json!({"type":"move_mm","body":id,"world_displacement_mm":delta})
}

#[test]
fn strict_metre_move_does_not_round_an_inexact_binary64_sum() {
    let mut session = KernelSessionV2::new("strict-metre").unwrap();
    let name = "old-mode";
    edit(&mut session, metre_box(name, 0.15));
    let before = session.export_checkpoint_json().unwrap();
    let cmd: KernelCommandV2 = serde_json::from_value(json!({
        "type":"move", "body":name, "world_displacement":{"x":0.6,"y":0.0,"z":0.0}
    }))
    .unwrap();
    let err = session.execute(cmd).unwrap_err();
    assert!(
        err.to_string().contains("not representable in binary64"),
        "{err}"
    );
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}

#[test]
fn decimal_box_and_world_move_preserve_local_topology_and_cold_undo() {
    let mut session = KernelSessionV2::new("millimetre-authoring").unwrap();
    let id = EntityIdV2("wall-box".into());
    edit(&mut session, grid_box(&id.0, [150, 0, 0]));
    let before = session.body(&id).unwrap().clone();
    assert_eq!(
        before.placement.frame().origin.x.to_bits(),
        0.15f64.to_bits()
    );
    assert!(before
        .vertices
        .iter()
        .any(|v| v.position == Vec3::new(150. / 1000., 600. / 1000., 3001. / 1000.)));
    assert_eq!(before.faces.len(), 6);
    let checkpoint = session.export_checkpoint_json().unwrap();
    let strict: KernelCommandV2 = serde_json::from_value(json!({
        "type":"move", "body":id.0, "world_displacement":{"x":0.6,"y":0.0,"z":0.0}
    }))
    .unwrap();
    let err = session.execute(strict).unwrap_err();
    assert!(
        err.to_string().contains("not representable in binary64"),
        "{err}"
    );
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);

    let reply = edit(&mut session, grid_move(&id.0, [600, -150, 3001]));
    assert_eq!(reply.revision, 2);
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected native move");
    };
    assert_eq!(change.upserted, [id.clone()]);
    assert!(change.topology.created.is_empty() && change.topology.deleted.is_empty());
    assert_eq!(change.topology.preserved.len(), 58); // 1 body + 1 shell + 6 faces + 6 loops + 24 coedges + 12 edges + 8 vertices.
    let moved = session.body(&id).unwrap().clone();
    assert_eq!(
        moved.placement.frame().origin,
        Vec3::new(0.75, -0.15, 3.001)
    );
    let mut unplaced = moved.clone();
    unplaced.placement = before.placement;
    assert_eq!(unplaced, before);
    let saved = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-mm", &saved).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &moved);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &before);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &moved);
}

#[test]
fn concave_orthogonal_mm_profile_authors_a_real_closed_prism() {
    let mut session = KernelSessionV2::new("mm-prism").unwrap();
    let id = EntityIdV2("prism".into());
    let outline = [
        [-150, -600],
        [450, -600],
        [450, 0],
        [0, 0],
        [0, -450],
        [-150, -450],
    ];
    edit(
        &mut session,
        json!({"type":"extrude_orthogonal_prism_mm","id":id.0,
        "origin_mm":[150,600,3001],"outline_mm":outline,"height_mm":3001}),
    );
    let body = session.body(&id).unwrap();
    assert_eq!(body.placement.frame().origin, Vec3::new(0.15, 0.6, 3.001));
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (12, 18, 8)
    );
    assert!(body
        .vertices
        .iter()
        .any(|v| v.position == Vec3::new(-0.15, -0.6, 3.001)));
    let volume = measure(body).unwrap().volume;
    // 600×600 − 150×450 square mm at 3001 mm tall.
    assert!(
        (volume - 292_500. * 3001. / 1_000_000_000.).abs() < 1e-10,
        "{volume}"
    );
}

#[test]
fn grid_refusals_leave_checkpoint_and_body_reservations_unchanged() {
    let mut session = KernelSessionV2::new("mm-refusals").unwrap();
    let uncanonical = f64::from_bits(0.15f64.to_bits() + 1);
    edit(&mut session, metre_box("off-grid", uncanonical));
    let mut off_grid_local = metre_box("off-grid-local", 0.15);
    off_grid_local["width"] = json!(uncanonical);
    edit(&mut session, off_grid_local);
    let mut oblique = metre_box("oblique-basis", 0.15);
    let a = std::f64::consts::FRAC_1_SQRT_2;
    oblique["placement"]["x_axis"] = json!({"x":a,"y":a,"z":0.0});
    oblique["placement"]["y_axis"] = json!({"x":-a,"y":a,"z":0.0});
    edit(&mut session, oblique);
    const BOUND: i64 = 1 << 26;
    edit(&mut session, grid_box("at-edge", [BOUND, 0, 0]));
    let before = session.export_checkpoint_json().unwrap();
    for (wire, reason) in [
        (
            grid_move("off-grid", [600, 0, 0]),
            "not a canonical whole millimetre",
        ),
        (
            grid_move("off-grid-local", [600, 0, 0]),
            "not a canonical whole millimetre",
        ),
        (grid_move("oblique-basis", [600, 0, 0]), "signed-cardinal"),
        (grid_move("at-edge", [1, 0, 0]), "millimetre bound"),
        (grid_move("at-edge", [i64::MIN, 0, 0]), "millimetre bound"),
        (grid_box("new", [BOUND + 1, 0, 0]), "millimetre bound"),
        (
            json!({"type":"box_mm","id":"new","origin_mm":[0,0,0],"size_mm":[150,0,3001]}),
            "expected positive",
        ),
        (
            json!({"type":"extrude_orthogonal_prism_mm","id":"new","origin_mm":[0,0,0],
            "outline_mm":[[0,0],[150,600],[0,600],[0,150]],"height_mm":3001}),
            "axis-aligned",
        ),
        (
            json!({"type":"extrude_orthogonal_prism_mm","id":"new","origin_mm":[0,0,0],
            "outline_mm":[[0,0],[600,0],[600,600],[150,600],[150,-150],[-150,-150],
                [-150,150],[0,150]],"height_mm":3001}),
            "crosses or touches",
        ),
    ] {
        let cmd = serde_json::from_str(&wire.to_string()).unwrap();
        let err = session.execute(cmd).unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
    }
    for wire in [
        json!({"type":"move_mm","body":"at-edge","world_displacement_mm":[0.001,0,0]}),
        json!({"type":"box_mm","id":"new","origin_mm":[0,0,0],"size_mm":[150.,600,3001]}),
        json!({"type":"box_mm","id":"new","origin_mm":[0,0,0],"size_mm":[150,600,3001],
            "width":0.15}),
        json!({"type":"extrude_orthogonal_prism_mm","id":"new","origin_mm":[0,0,0],
            "outline_mm":vec![[0,0]; 65], "height_mm":3001}),
    ] {
        assert!(
            serde_json::from_str::<KernelCommandV2>(&wire.to_string()).is_err(),
            "{wire}"
        );
    }
    edit(&mut session, grid_box("new", [0, 0, 0]));
}

#[test]
fn integer_cardinal_side_chart_is_not_built_by_rounded_normalization() {
    let mut session = KernelSessionV2::new("mm-cardinal").unwrap();
    edit(
        &mut session,
        json!({"type":"extrude_orthogonal_prism_mm","id":"small",
        "origin_mm":[0,0,0],"outline_mm":[[0,0],[49,0],[49,98],[0,98]],"height_mm":49}),
    );
    let id = EntityIdV2("small".into());
    let body = session.body(&id).unwrap();
    let volume = measure(body).unwrap().volume;
    assert!((volume - 49. * 98. * 49. / 1_000_000_000.).abs() < 1e-12);
    edit(&mut session, grid_move(&id.0, [150, 600, 3001]));
    assert_eq!(
        session.body(&id).unwrap().placement.frame().origin,
        Vec3::new(0.15, 0.6, 3.001)
    );
}

#[test]
fn move_of_an_existing_signed_cardinal_body_uses_world_not_local_axes() {
    let mut session = KernelSessionV2::new("mm-world").unwrap();
    let id = EntityIdV2("rotated".into());
    let mut input = metre_box(&id.0, 0.15);
    input["placement"]["x_axis"] = json!({"x":0.0,"y":1.0,"z":0.0});
    input["placement"]["y_axis"] = json!({"x":-1.0,"y":0.0,"z":0.0});
    edit(&mut session, input);
    let before = session.body(&id).unwrap().clone();
    edit(&mut session, grid_move(&id.0, [600, 0, -150]));
    let mut moved = session.body(&id).unwrap().clone();
    assert_eq!(moved.placement.frame().origin, Vec3::new(0.75, 0.0, -0.15));
    assert_eq!(moved.placement.frame().x_axis, Vec3::unit_y());
    assert_eq!(moved.placement.frame().y_axis, -Vec3::unit_x());
    moved.placement = before.placement;
    assert_eq!(moved, before);
}
