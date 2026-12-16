use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn sample() -> Prism {
    Prism::create_box("b1", [10., 8., 6.]).unwrap()
}

fn ids(top: &PrismTopology) -> BTreeSet<String> {
    let mut unique = BTreeSet::from([top.shell_id.clone()]);
    let mut uses = BTreeMap::<String, Vec<_>>::new();
    assert_eq!(top.faces.len(), 6);
    for f in &top.faces {
        assert!(unique.insert(f.face_id.clone()));
        assert!(unique.insert(f.loop_id.clone()));
        for i in 0..4 {
            uses.entry(f.edge_ids[i].clone())
                .or_default()
                .push((f.corners[i], f.corners[(i + 1) % 4]));
        }
    }
    assert_eq!(uses.len(), 12);
    for (id, pairs) in uses {
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0], (pairs[1].1, pairs[1].0));
        assert!(unique.insert(id));
    }
    unique
}

#[test]
fn every_signed_edit_preserves_all_incidence_ids_before_display() {
    let model = sample();
    let original = model.topology().unwrap();
    assert_eq!(original.volume, 480.);
    let frozen = ids(&original);
    assert!(frozen.contains("b1/edge/x+/z+"));
    for (axis, area) in [("x", 48.), ("y", 60.), ("z", 80.)] {
        for sign in ["+", "-"] {
            let face = format!("b1/face/{axis}{sign}");
            let edited = model.resize_face(&face, -2.).unwrap();
            let topo = edited.topology().unwrap();
            assert_eq!(topo.volume, 480. - 2. * area);
            assert_eq!(ids(&topo), frozen);
            let restored = edited.resize_face(&face, 2.).unwrap().topology().unwrap();
            assert_eq!(ids(&restored), frozen);
            for (a, b) in original.faces.iter().zip(restored.faces) {
                assert_eq!(a.corners, b.corners);
            }
        }
    }
    assert_eq!(model.topology().unwrap().volume, 480.);
}

#[test]
fn frozen_handle_is_not_a_face_slot_or_triangle_index() {
    let mut model = sample();
    let id = "b1/face/z+";
    let before = ids(&model.topology().unwrap());
    model.solid.faces.rotate_left(2);
    let edited = model.resize_face(id, -2.).unwrap();
    let top = edited.topology().unwrap();
    assert_eq!(ids(&top), before);
    let i = top.faces.iter().position(|f| f.face_id == id).unwrap();
    let mesh = edited.tessellate().unwrap();
    assert_eq!(mesh.id, "b1");
    assert_eq!(mesh.indices.len(), 36);
    assert!(mesh.indices[6 * i..6 * i + 6]
        .iter()
        .all(|&j| mesh.positions[j as usize][2] == 4.));
}

#[test]
fn reject_invalid_commands_without_replacing_shell() {
    use PrismError::*;
    assert_eq!(Prism::create_box("", [1.; 3]).unwrap_err(), InvalidShellId);
    for n in [0., -1., TOL, f64::INFINITY, f64::NAN] {
        assert_eq!(
            Prism::create_box("b1", [1., 1., n]).unwrap_err(),
            InvalidDimensions
        );
    }
    let model = sample();
    for d in [0., TOL, f64::NEG_INFINITY, f64::NAN] {
        assert_eq!(
            model.resize_face("b1/face/z+", d).unwrap_err(),
            InvalidDistance
        );
    }
    for d in [-7., -6., -6. + TOL / 2.] {
        assert_eq!(
            model.resize_face("b1/face/z+", d).unwrap_err(),
            WouldCollapse
        );
    }
    assert_eq!(
        model.resize_face("b2/face/z+", 1.).unwrap_err(),
        UnknownFace
    );
    assert_eq!(model.topology().unwrap().volume, 480.);
}

#[test]
fn recheck_geometry_instead_of_trusting_persisted_metadata() {
    let mut bad = sample();
    bad.solid.faces[0].loops[0].edges[1].curve.control_points[0]
        .pos
        .x += TOL / 2.;
    assert_eq!(
        bad.resize_face("b1/face/z+", -1.).unwrap_err(),
        PrismError::InvalidShell
    );
    assert!(bad.tessellate().is_err());
    let mut rotated = sample();
    rotated.solid = rotated.solid.rotate_axis(Vec3::zero(), Vec3::unit_z(), 30.);
    assert_eq!(
        rotated.topology().unwrap_err(),
        PrismError::UnsupportedGeometry
    );
    rotated.solid = BrepSolid::cylinder(Vec3::zero(), 3., 2.);
    assert_eq!(
        rotated.topology().unwrap_err(),
        PrismError::UnsupportedGeometry
    );
}

#[test]
fn survey_coordinates_remain_authoritative_when_f32_display_would_collapse() {
    let mut far = Prism::create_box("survey", [0.125; 3]).unwrap();
    far.solid = far.solid.translate(Vec3::new(100_000_000., 0., 0.));
    assert_eq!(
        far.resize_face("survey/face/x+", 0.125)
            .unwrap()
            .topology()
            .unwrap()
            .volume,
        0.25 * 0.125 * 0.125
    );
    assert_eq!(far.tessellate().unwrap_err(), PrismError::PrecisionLoss);
}
