use super::*;
use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
fn wall() -> BrepBodyV2 {
    let seg = |r: f64, a: f64, s: f64| ProfileSegment::Arc {
        center: [0., 0.],
        radius: r,
        start_angle: a,
        sweep_angle: s,
    };
    let l = |start, end| ProfileSegment::Line { start, end };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        holes: vec![],
        outer: vec![
            seg(5., 0., FRAC_PI_2),
            l([0., 5.], [0., 4.]),
            seg(4., FRAC_PI_2, -FRAC_PI_2),
            l([4., 0.], [5., 0.]),
        ],
    };
    create_extrude_profile(BodyId("wall".into()), &profile, Vec3::new(0., 0., 8.), 1e-9).unwrap()
}
fn run(b: &BrepBodyV2) -> R<BooleanResultV2> {
    cut_radial_opening(
        b,
        &FaceId("side:0:0".into()),
        &FaceId("side:0:2".into()),
        rng(0.3, 0.8),
        rng(0.25, 0.75),
        1e-9,
    )
}
#[test]
fn curved_opening_closed_real_arcs_and_cold_reopen() {
    let src = wall();
    let mut res = run(&src).unwrap();
    let b = res.bodies.pop().unwrap();
    assert_eq!(b.faces.len(), src.faces.len() + 4);
    assert_eq!(b.edges.len(), src.edges.len() + 12);
    assert!(b.coedges.iter().all(|c| c.twin.is_some()));
    assert_eq!(
        b.faces.iter().filter(|f| !f.inner_loops.is_empty()).count(),
        2
    );
    assert_eq!(
        b.edges
            .iter()
            .filter(|e| e.id.0.starts_with(TAG) && matches!(e.curve, Curve3D::Arc { .. }))
            .count(),
        4
    );
    assert_eq!(res.evolution.preserved.len(), refs(&src).len());
    assert_eq!(res.evolution.created.len(), 54);
    let cold = migrate::decode_v2_json(&serde_json::to_string(&b).unwrap()).unwrap();
    validate::validate(&cold, 1e-9).unwrap();
    assert_eq!(b, cold);
}
#[test]
fn curved_opening_refuses_false_twin_bad_trim_and_unbounded_interval() {
    let src = wall();
    assert!(cut_radial_opening(
        &src,
        &src.faces[2].id,
        &src.faces[4].id,
        rng(-0.5, 0.5),
        rng(0.25, 0.75),
        1e-9
    )
    .is_err());
    let mut b = run(&src).unwrap().bodies.remove(0);
    let old = b.clone();
    b.coedges.last_mut().unwrap().twin = None;
    assert!(validate::validate(&b, 1e-9).is_err());
    let mut b = old;
    let f = b
        .faces
        .iter_mut()
        .find(|f| f.id.0 == tag("reveal1"))
        .unwrap();
    f.orientation = Orientation::Reversed;
    assert!(validate::validate(&b, 1e-9).is_err());
}
#[test]
fn curved_opening_removes_analytic_sector_volume_and_draws_clear_aperture() {
    let src = wall();
    let out = run(&src).unwrap().bodies.remove(0);
    let base = measure::measure(&src).unwrap();
    let m = measure::measure(&out).unwrap();
    assert!((base.volume - m.volume - 9.).abs() < 1e-10);
    let w = (5_f64.powi(2) + 5. * 4. + 4_f64.powi(2)) * 2. / (3. * 9.);
    let q = Vec3::new(
        w * (0.8_f64.sin() - 0.3_f64.sin()) / 0.5,
        w * (0.3_f64.cos() - 0.8_f64.cos()) / 0.5,
        4.,
    );
    let expected = (base.centroid * base.volume - q * 9.) * (1. / m.volume);
    assert!(m.centroid.distance(expected) < 1e-10);
    assert!((m.area - (base.area + 2. * (2.25 + 4.) - 18.)).abs() < 1e-10);
    let disp = tessellate::tessellate(&out, 0.005).unwrap();
    for id in [
        "radial-cut/reveal0",
        "radial-cut/reveal1",
        "radial-cut/reveal2",
        "radial-cut/reveal3",
    ] {
        assert!(disp.triangle_face_ids.contains(&FaceId(id.into())));
    }
    for (tri, id) in disp
        .mesh
        .indices
        .chunks_exact(3)
        .zip(disp.triangle_face_ids)
    {
        if id.0 == "side:0:0" || id.0 == "side:0:2" {
            let [a, b, c] =
                [tri[0], tri[1], tri[2]].map(|i| Vec3::from_f32(disp.mesh.positions[i as usize]));
            let mid = (a + b + c) * (1. / 3.);
            let theta = mid.y.atan2(mid.x);
            assert!(
                !(theta > 0.3 && theta < 0.8 && mid.z > 2. && mid.z < 6.),
                "triangle spans the aperture"
            );
        }
    }
}

#[test]
fn curved_opening_refuses_second_cut_touching_rim_and_forged_geometry() {
    let src = wall();
    for (a, h) in [
        (rng(0.0, 0.5), rng(0.25, 0.75)),
        (rng(0.3, 0.8), rng(0.75, 1.0)),
        (rng(0.3, 0.3), rng(0.25, 0.75)),
    ] {
        assert!(cut_radial_opening(
            &src,
            &FaceId("side:0:0".into()),
            &FaceId("side:0:2".into()),
            a,
            h,
            1e-9
        )
        .is_err());
    }
    let b = run(&src).unwrap().bodies.remove(0);
    assert!(run(&b).is_err());
    let mut reordered = b.clone();
    reordered.faces.reverse();
    reordered.edges.reverse();
    reordered.coedges.reverse();
    reordered.vertices.reverse();
    validate::validate(&reordered, 1e-9).unwrap();
    let mut corrupt = b;
    let e = corrupt
        .edges
        .iter_mut()
        .find(|e| e.id.0 == tag("e0-1"))
        .unwrap();
    if let Curve3D::Arc { radius, .. } = &mut e.curve {
        *radius = radius.next_up();
    } else {
        panic!("expected arc")
    }
    assert!(validate::validate(&corrupt, 1e-9).is_err());
}
include!("curved_opening_copy_tests.rs");
