use super::*;

const WHOLE_OUT: &str =
    include_str!("../../../../corpus/failures/kernel/offset-cylinder-whole-out.json");
const WHOLE_IN: &str =
    include_str!("../../../../corpus/failures/kernel/offset-cylinder-whole-in.json");
const WALL_OUT: &str =
    include_str!("../../../../corpus/failures/kernel/offset-cylinder-wall-out.json");
const CAP_OUT: &str =
    include_str!("../../../../corpus/failures/kernel/offset-cylinder-cap-out.json");
const OPEN_WHOLE: &str =
    include_str!("../../../../corpus/failures/kernel/offset-cylinder-open-whole.json");
const OPEN_FACE: &str =
    include_str!("../../../../corpus/failures/kernel/offset-cylinder-open-face.json");

fn instantiated(json: &str) -> (KernelSessionV2, EntityIdV2, Cmd, Value) {
    let row: Value = serde_json::from_str(json).unwrap();
    let mut cmds: Vec<Cmd> = serde_json::from_value(row["commands"].clone()).unwrap();
    let edit = cmds.pop().unwrap();
    let expected = row
        .get("expected")
        .or_else(|| row.get("expected_open_cylinder"))
        .unwrap()
        .clone();
    let id = EntityIdV2(expected["body_id"].as_str().unwrap().into());
    let mut session = KernelSessionV2::new("offset-cylinder-native").unwrap();
    for c in cmds {
        session.execute(c).unwrap();
    }
    (session, id, edit, expected)
}

#[test]
fn closed_cylinder_whole_wall_and_cap_edits_have_distinct_exact_supports() {
    for (i, fixture) in [WHOLE_OUT, WHOLE_IN, WALL_OUT, CAP_OUT]
        .into_iter()
        .enumerate()
    {
        let (mut s, id, edit, want) = instantiated(fixture);
        let original = s.body(&id).unwrap().clone();
        let result = preview_commit_reopen(&mut s, &id, edit);
        assert_eq!(result.id, original.id);
        assert_eq!(result.placement, original.placement);
        assert_eq!(result.shells, original.shells);
        assert_eq!(result.loops, original.loops);
        assert_eq!(
            (
                result.vertices.len(),
                result.edges.len(),
                result.faces.len()
            ),
            (2, 3, 3)
        );
        for (a, b) in original.coedges.iter().zip(&result.coedges) {
            assert_eq!(
                (&a.id, &a.edge, &a.twin, a.orientation),
                (&b.id, &b.edge, &b.twin, b.orientation)
            );
        }
        let Surface3D::Cylinder { frame, radius } = result.faces[0].surface else {
            panic!("analytic cylinder");
        };
        let axis: ParameterRange = serde_json::from_value(want["axial"].clone()).unwrap();
        assert_eq!(frame, Plane::xy());
        assert_eq!(radius, want["radius"].as_f64().unwrap());
        assert_eq!(result.faces[0].domain.v, axis);
        for (j, station) in [axis.min, axis.max].into_iter().enumerate() {
            let Surface3D::Plane { frame: cap } = result.faces[j + 1].surface else {
                panic!("actual disk support")
            };
            let Curve3D::Circle {
                frame: rim,
                radius: rr,
            } = result.edges[j].curve
            else {
                panic!("unbroken analytic rim")
            };
            assert_eq!(cap.origin, Vec3::new(0., 0., station));
            assert_eq!(rim, cap);
            assert_eq!(radius, rr);
            assert_eq!(result.vertices[j].position, Vec3::new(radius, 0., station));
            assert_eq!(result.vertices[j].id, original.vertices[j].id);
            assert_eq!(result.edges[j].id, original.edges[j].id);
            assert_eq!(result.faces[j + 1].id, original.faces[j + 1].id);
        }
        if i == 3 {
            assert_eq!(result.faces[1], original.faces[1]);
            assert_eq!(result.edges[0], original.edges[0]);
        }
        let m = measure(&result).unwrap();
        let center: Vec3 = serde_json::from_value(want["centroid"].clone()).unwrap();
        assert!(m.centroid.distance(center) < 1e-12);
        assert!((m.volume - want["volume"].as_f64().unwrap()).abs() < 1e-12);
        assert!((m.area - want["area"].as_f64().unwrap()).abs() < 1e-12);
    }
}

#[test]
fn native_closed_cylinder_keeps_a_cropped_generator_parameter_domain() {
    let (mut s, id, _, _) = instantiated(WHOLE_OUT);
    let original = s.body(&id).unwrap();
    let mut adjust = original.clone();
    adjust.id = BodyId("cropped-cylinder-generator".into());
    let shape_id = EntityIdV2::from(&adjust.id);
    let e = adjust
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::Line { .. }))
        .unwrap();
    let seam = e.id.clone();
    let Curve3D::Line { start, end } = e.curve else {
        panic!("actual generator");
    };
    let d = end - start;
    e.curve = Curve3D::Line {
        start: start - d * 0.5,
        end: end + d * 0.5,
    };
    e.domain = ParameterRange {
        min: 0.25,
        max: 0.75,
    };
    let wanted_domain = e.domain;
    adjust.faces.reverse();
    adjust.coedges.reverse();
    adjust.edges.reverse();
    validate(&adjust, T).unwrap();
    s.execute(Cmd::ImportBrep {
        archive: serde_json::to_string(&adjust).unwrap(),
    })
    .unwrap();

    let result = preview_commit_reopen(
        &mut s,
        &shape_id,
        Cmd::OffsetSolid {
            body: adjust.id,
            signed_distance: 0.1875,
        },
    );
    let edge = result.edges.iter().find(|e| e.id == seam).unwrap();
    assert_eq!(edge.domain, wanted_domain);
    assert_eq!(
        edge.curve,
        Curve3D::Line {
            start: Vec3::new(1.125, 0., -1.09375),
            end: Vec3::new(1.125, 0., 2.53125),
        }
    );
    assert!((measure(&result).unwrap().volume - 7.206641741486742).abs() < 1e-12);
}

#[test]
fn offset_srf_open_quarter_remains_open_in_whole_and_selected_face_modes() {
    for fixture in [OPEN_WHOLE, OPEN_FACE] {
        let (mut s, id, edit, want) = instantiated(fixture);
        let source = s.body(&id).unwrap().clone();
        let body = preview_commit_reopen(&mut s, &id, edit);
        assert_eq!(body.coedges, source.coedges);
        assert_eq!(body.loops, source.loops);
        assert_eq!(body.shells, source.shells);
        assert_eq!(body.faces[0].domain, source.faces[0].domain);
        assert!(matches!(body.shells.as_slice(), [shell] if shell.kind == ShellKind::Open));
        assert_eq!(
            (body.vertices.len(), body.edges.len(), body.faces.len()),
            (4, 4, 1)
        );
        let radius = want["radius"].as_f64().unwrap();
        for e in &body.edges {
            if let Curve3D::Arc { radius: actual, .. } = e.curve {
                assert_eq!(actual, radius);
            }
        }
        let a = spline_area_bounds(&body, T, 1e-10).unwrap();
        let area = want["area"].as_f64().unwrap();
        assert!(a.lower <= area && area <= a.upper && a.upper - a.lower <= 1e-10);
        assert!(measure(&body).is_err());
        let display = tessellate(&body, 0.0001).unwrap();
        assert!(!display.triangle_face_ids.is_empty());
        assert!(display
            .triangle_face_ids
            .iter()
            .all(|id| id == &body.faces[0].id));
        assert!(display.mesh.positions.iter().all(|p| {
            p[0] >= -1e-6
                && p[1] >= -1e-6
                && ((p[0] as f64).hypot(p[1] as f64) - radius).abs() < 2e-6
        }));
    }
}

#[test]
fn collapsing_actual_cylinder_radius_or_cap_clearance_does_not_write() {
    let (mut s, id, _, _) = instantiated(WHOLE_OUT);
    let source = s.body(&id).unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    for edit in [
        Cmd::OffsetSolid {
            body: source.id.clone(),
            signed_distance: -0.8,
        },
        Cmd::OffsetFace {
            target: FaceTargetV2 {
                body: source.id.clone(),
                face: source.faces[0].id.clone(),
            },
            signed_distance: -0.9375,
        },
        Cmd::OffsetFace {
            target: FaceTargetV2 {
                body: source.id.clone(),
                face: source.faces[2].id.clone(),
            },
            signed_distance: -1.4375,
        },
    ] {
        assert!(s
            .execute(Cmd::Preview {
                owner: "collapsed-cylinder".into(),
                base_revision: revision,
                edit: Box::new(edit),
            })
            .is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}
