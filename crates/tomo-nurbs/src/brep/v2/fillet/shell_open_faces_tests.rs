use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
use tomo_geom::{Plane, Vec3};

const T: f64 = 1e-9;
fn box_solid() -> BrepBodyV2 {
    create_box(
        BodyId("member".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        6.,
        4.,
        2.,
    )
    .unwrap()
}
fn prism(points: &[[f64; 2]]) -> BrepBodyV2 {
    let outer = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    create_extrude_profile(
        BodyId("member".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        T,
    )
    .unwrap()
}
fn pick(body: &BrepBodyV2, n: Vec3) -> FaceId {
    body.faces
        .iter()
        .find(|f| normal(f, OP).unwrap() == n)
        .unwrap()
        .id
        .clone()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} vs {b}")
}
fn exchange(b: &BrepBodyV2) {
    for s in [StepSchema::Ap214, StepSchema::Ap242] {
        let raw = write_step(b, s).unwrap();
        assert!(raw.contains("MANIFOLD_SOLID_BREP(") && raw.contains("FACE_BOUND("));
        assert!(!raw.contains("FACETED_BREP("));
        let reopened = read_step(&raw).unwrap();
        assert_eq!(&reopened, b);
    }
}
#[test]
fn selected_end_becomes_flat_rim_but_is_still_one_closed_solid() {
    let b = box_solid();
    let top = pick(&b, Vec3::new(0., 0., 1.));
    let r = shell_open_faces(&b, std::slice::from_ref(&top), 0.25, T).unwrap();
    let o = &r.body;
    assert_eq!(o.placement, b.placement);
    assert_eq!(o.shells.len(), 1);
    assert_eq!(o.shells[0].kind, ShellKind::Outer);
    assert_eq!(o.faces.len(), 11);
    let rim = o.faces.iter().find(|f| f.id == top).unwrap();
    assert_eq!(rim.inner_loops.len(), 1);
    let hole = o.loops.iter().find(|l| l.id == rim.inner_loops[0]).unwrap();
    for cid in &hole.coedges {
        let c = o.coedges.iter().find(|c| &c.id == cid).unwrap();
        let tw = o
            .coedges
            .iter()
            .find(|x| Some(&x.id) == c.twin.as_ref())
            .unwrap();
        assert_eq!(tw.twin.as_ref(), Some(&c.id));
        let e = o.edges.iter().find(|e| e.id == c.edge).unwrap();
        let Curve3D::Line { start, end } = e.curve else {
            panic!("not a straight aperture")
        };
        assert_eq!((start.z, end.z), (2., 2.));
    }
    assert_eq!(r.evolution.preserved, same_ids(&b).preserved);
    assert_eq!(
        r.evolution.created.len() + r.evolution.preserved.len(),
        same_ids(o).preserved.len()
    );
    close(measure(o).unwrap().volume, 48. - 5.5 * 3.5 * 1.75);
    exchange(o);
}
#[test]
fn opposite_apertures_roundtrip_and_input_order_does_not_matter() {
    let b = box_solid();
    let hi = pick(&b, Vec3::new(0., 0., 1.));
    let lo = pick(&b, Vec3::new(0., 0., -1.));
    let a = shell_open_faces(&b, &[hi.clone(), lo.clone()], 0.25, T).unwrap();
    let z = shell_open_faces(&b, &[lo, hi], 0.25, T).unwrap();
    assert_eq!(a, z);
    assert_eq!(a.body.faces.len(), 10);
    close(measure(&a.body).unwrap().volume, 48. - 5.5 * 3.5 * 2.);
    exchange(&a.body);
}
#[test]
fn oblique_triangle_is_not_an_axis_box_special_case() {
    let b = prism(&[[0., 0.], [3., 0.], [0., 4.]]);
    let top = pick(&b, Vec3::new(0., 0., 1.));
    let r = shell_open_faces(&b, &[top], 0.25, T).unwrap();
    close(
        measure(&r.body).unwrap().volume,
        24. - 6. * 0.75 * 0.75 * 3.75,
    );
    // The 3–4–5 prism now has an exact translated-cap witness and
    // preserves its authored 1.0000000000000002 Y without normalization.
    // The shell with rim/inner wall is not that prism and still refuses.
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&b, schema).unwrap();
        let back = read_step(&step).unwrap();
        assert_eq!(back, b);
        assert_eq!(write_step(&back, schema).unwrap(), step);
        assert_eq!((back.vertices.len(), back.edges.len(), back.faces.len()), (6, 9, 5));
        assert!(back.coedges.iter().all(|c| c.twin.is_some()));
        assert!(step.contains("MANIFOLD_SOLID_BREP("));
        assert!(!step.contains("FACETED_BREP"));
        let measured = measure(&back).unwrap();
        close(measured.volume, 24.);
        close(measured.area, 60.);
        assert!(matches!(
            write_step(&r.body, schema),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}
#[test]
fn canonical_oblique_prism_retains_exact_chart_in_both_step_schemas() {
    // The 8–15–17 side uses a genuine noncardinal unit chart in binary64.
    // The triangle has inradius 3, so inward distance 0.75 scales its
    // cross-sectional dimensions by 3/4. Only the bottom support rises.
    let b = prism(&[[0., 0.], [8., 0.], [0., 15.]]);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert!(write_step(&b, schema).is_ok());
    }
    let top = pick(&b, Vec3::unit_z());
    let r = shell_open_faces(&b, &[top], 0.75, T).unwrap();
    close(
        measure(&r.body).unwrap().volume,
        240. - 60. * 0.75 * 0.75 * 3.25,
    );
    exchange(&r.body);
}
#[test]
fn touching_faces_collapse_curved_or_malformed_reject_without_mutation() {
    let b = box_solid();
    let before = b.clone();
    let top = pick(&b, Vec3::new(0., 0., 1.));
    let side = pick(&b, Vec3::new(1., 0., 0.));
    for h in [0., -1., T, f64::NAN, 2., 3.] {
        assert!(shell_open_faces(&b, std::slice::from_ref(&top), h, T).is_err());
    }
    for ids in [
        vec![],
        vec![top.clone(), top.clone()],
        vec![FaceId("unknown".into())],
    ] {
        assert!(shell_open_faces(&b, &ids, 0.25, T).is_err());
    }
    assert!(matches!(
        shell_open_faces(&b, &[top.clone(), side], 0.25, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let curved = create_cylinder(BodyId("pipe".into()), b.placement, 2., 4.).unwrap();
    assert!(shell_open_faces(&curved, std::slice::from_ref(&curved.faces[0].id), 0.25, T).is_err());
    let concave = prism(&[[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 3.], [0., 3.]]);
    assert!(shell_open_faces(&concave, &[pick(&concave, Vec3::new(0., 0., 1.))], 0.25, T).is_err());
    let mut bad = b.clone();
    bad.coedges[0].twin = None;
    assert!(shell_open_faces(&bad, &[top], 0.25, T).is_err());
    assert_eq!(b, before);
}

#[test]
fn surveyed_side_opening_preserves_placement_and_avoids_reserved_ids() {
    let mut b = box_solid();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e8, -2e7, 900.),
        ..Plane::yz()
    })
    .unwrap();
    let old = b.vertices[0].id.clone();
    let reserved = VertexId("shell:inside:existing".into());
    b.vertices[0].id = reserved.clone();
    for e in &mut b.edges {
        if e.start == old {
            e.start = reserved.clone();
        }
        if e.end == old {
            e.end = reserved.clone();
        }
    }
    let pick = pick(&b, Vec3::unit_x());
    let r = shell_open_faces(&b, &[pick], 0.25, T).unwrap();
    assert_eq!(r.body.placement, b.placement);
    assert!(r.body.vertices.iter().any(|v| v.id == reserved));
    close(measure(&r.body).unwrap().volume, 48. - 5.75 * 3.5 * 1.5);
    exchange(&r.body);
}
