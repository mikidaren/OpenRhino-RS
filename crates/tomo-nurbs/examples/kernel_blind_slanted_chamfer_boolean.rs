use std::{env, fs};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    validate::validate,
    BodyId, RigidPlacement, ShellKind,
};

fn main() {
    let args: Vec<_> = env::args().collect();
    let mut report = Vec::new();
    for ln in fs::read_to_string(&args[1]).unwrap().lines() {
        let Some((_, raw)) = ln.split_once("kernel_blind_feature_oracle ") else {
            continue;
        };
        let row: serde_json::Value = serde_json::from_str(raw).unwrap();
        if row["family"] != "chamfer_slanted_extrusion" {
            continue;
        }
        let idx = row["index"].as_u64().unwrap();
        assert_eq!(row["status"], "accepted_oracle");
        let src: Vec<Cmd> = serde_json::from_value(row["setup"].clone()).unwrap();
        let bevel: Cmd = serde_json::from_value(row["command"].clone()).unwrap();
        let [Cmd::ExtrudeProfile {
            id,
            profile,
            displacement,
        }] = src.as_slice()
        else {
            panic!("stock setup")
        };
        let outer = profile.frame.frame();
        let height = displacement.dot(outer.normal);
        assert!(height > 0. && height < 16.);
        // A true transverse slab at local h/2. The fixed cutter is much
        // wider than these original profiles; no box substitutes the stock.
        let at =
            outer.origin + outer.normal * (0.5 * height) - outer.x_axis * 16. - outer.y_axis * 16.;
        let tool_id = BodyId("true-transverse-tool".into());
        let tool = Cmd::Box {
            id: tool_id.clone(),
            placement: RigidPlacement::try_from(Plane {
                origin: at,
                ..outer
            })
            .unwrap(),
            width: 32.,
            depth: 32.,
            height,
        };
        for chamfered in [false, true] {
            let mut s = KernelSessionV2::new("follow-on-slanted-boolean").unwrap();
            s.execute(src[0].clone()).unwrap();
            if chamfered {
                s.execute(bevel.clone()).unwrap();
            }
            let before_mass = measure(s.body(&EntityIdV2::from(id)).unwrap())
                .unwrap()
                .volume;
            s.execute(tool.clone()).unwrap();
            let before = s.export_checkpoint_json().unwrap();
            let depths = s.history_depths();
            let revision = s.revision();
            let cmd = Cmd::Boolean {
                operation: BooleanOpV2::Difference,
                left: id.clone(),
                right: tool_id.clone(),
            };
            let value = match s.execute(cmd.clone()) {
                Ok(reply) => {
                    let solids: Vec<_> = s.entities().filter_map(|(_, e)| e.body()).collect();
                    let total: f64 = solids
                        .iter()
                        .map(|b| {
                            validate(b, 1e-9).unwrap();
                            assert!(b.shells.iter().all(|sh| sh.kind != ShellKind::Open));
                            measure(b).unwrap().volume
                        })
                        .sum();
                    assert_eq!(reply.revision, revision + 1);
                    assert!(matches!(reply.output, KernelOutputV2::Edited { .. }));
                    assert_eq!(solids.len(), 1);
                    assert!((total - before_mass * 0.5).abs() < 1e-7);
                    serde_json::json!({"status":"published","volume":total,"bodies":solids.len()})
                }
                Err(e) => {
                    assert_eq!(revision, s.revision());
                    assert_eq!(depths, s.history_depths());
                    assert_eq!(before, s.export_checkpoint_json().unwrap());
                    serde_json::json!({"status":"refusal","error":e.to_string(),"zero_write":true})
                }
            };
            eprintln!("slanted-follow-on[{idx}] chamfered={chamfered}: {value}");
            report.push(serde_json::json!({"index":idx,"chamfered":chamfered,"outcome":value,
                "stock_setup":&src[0],"native_chamfer":&bevel,"cutter":&tool,"boolean":&cmd,
                "expected":{"before":before_mass,"removed":0.5*before_mass,"retained":0.5*before_mass}}));
        }
    }
    assert_eq!(report.len(), 16);
    // Two positive controls: the exact same slab algorithm against a
    // certified cardinal box and then its closed chamfered counterpart.
    for chamfered in [false, true] {
        let mut s = KernelSessionV2::new("follow-on-cardinal-control").unwrap();
        let id = BodyId("control".into());
        let cutter = BodyId("cut".into());
        s.execute(Cmd::Box {
            id: id.clone(),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 4.,
            depth: 3.,
            height: 2.,
        })
        .unwrap();
        if chamfered {
            let e=s.body(&EntityIdV2::from(&id)).unwrap().edges.iter().find(|e|matches!(e.curve,
                tomo_nurbs::brep::v2::Curve3D::Line{start,end} if start.x==0.&&start.y==0.&&end.x==0.&&end.y==0.)).unwrap().id.clone();
            s.execute(Cmd::ChamferEdge {
                target: tomo_nurbs::brep::v2::command::EdgeTargetV2 {
                    body: id.clone(),
                    edge: e,
                },
                distance: 0.25,
                new_face: tomo_nurbs::brep::v2::FaceId("bevel".into()),
            })
            .unwrap();
        }
        s.execute(Cmd::Box {
            id: cutter.clone(),
            placement: RigidPlacement::try_from(Plane {
                origin: Vec3::new(-16., -16., 1.),
                ..Plane::xy()
            })
            .unwrap(),
            width: 32.,
            depth: 32.,
            height: 2.,
        })
        .unwrap();
        let before = s.export_checkpoint_json().unwrap();
        match s.execute(Cmd::Boolean {
            operation: BooleanOpV2::Difference,
            left: id,
            right: cutter,
        }) {
            Ok(_) => {
                let volumes: Vec<_> = s
                    .entities()
                    .filter_map(|(_, e)| e.body())
                    .map(|b| measure(b).unwrap().volume)
                    .collect();
                assert_eq!(volumes.len(), 1);
                let m = if chamfered { 11.96875 } else { 12. };
                assert!((volumes[0] - m).abs() < 1e-9);
                eprintln!("cardinal positive control chamfered={chamfered}: published {m}");
            }
            Err(e) => {
                assert_eq!(before, s.export_checkpoint_json().unwrap());
                eprintln!("cardinal control chamfered={chamfered}: refusal {e}");
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
