use super::*;
use crate::brep::v2::{
    measure::{measure, volume_centroid},
    primitives::{create_box, create_sphere},
    sweep_extrude::create_heightfield_solid,
    tessellate::tessellate,
};

#[test]
fn waveb_curved_closed_cap_dispatch_near_flat_and_ordinary_analytic() {
    // Slope ranges from 3 to 5 m: true quadratic sag is e/4, not zero.
    // At the requested display tolerance it may be represented by one
    // chord; STEP controls and mass MUST still come from the real spline.
    let eps = 2f64.powi(-16);
    for axis in [IsoAxis::U, IsoAxis::V] {
        let transverse_x = axis == IsoAxis::U;
        let [w, d] = if transverse_x { [12., 8.] } else { [8., 12.] };
        let cp = (0..3)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    let v = if transverse_x { j } else { i };
                    ControlPoint::new(
                        Vec3::new(
                            w / 2. * i as f64,
                            d / 2. * j as f64,
                            3. + v as f64 + if i == 1 && j == 1 { eps } else { 0. },
                        ),
                        1.,
                    )
                })
            })
            .collect();
        let k = vec![0., 0., 0., 1., 1., 1.];
        let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
        let frame = Plane {
            origin: Vec3::new(12., -4., 7.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        };
        let placement = RigidPlacement::try_from(frame).unwrap();
        let source = create_heightfield_solid(id("near-flat"), frame, w, d, &s, TOL).unwrap();
        let mut cutter = if !transverse_x {
            vertical_cutter(0.)
        } else {
            let chart = Plane {
                origin: Vec3::new(6., 0., 0.),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x(),
            };
            let uv = [[0., 0.], [8., 0.], [8., 8.], [0., 8.]];
            let p = PlanarProfile {
                frame: chart,
                outer: (0..4)
                    .map(|i| ProfileSegment::Line {
                        start: uv[i],
                        end: uv[(i + 1) % 4],
                    })
                    .collect(),
                holes: vec![],
            };
            create_planar_srf(id("near-v"), &p, TOL).unwrap()
        };
        cutter.placement = placement;
        let r = cut_closed(&source, &cutter).unwrap().unwrap();
        assert_eq!(r.section.axis, axis);
        for (j, b) in r.bodies.iter().enumerate() {
            let m = volume_centroid(b, TOL).unwrap();
            let h = 4. + eps / 9.;
            let along = 8. * (13. / 6. + eps / 18.) / h;
            let depth = 12. * (1. + 5. * eps / 144.) / h;
            let depth = if j == 0 { depth } else { 12. - depth };
            let z = (49. / 3. + 8. * eps / 9. + 4. * eps * eps / 225.) / (2. * h);
            let expected = if transverse_x {
                Vec3::new(12. + z, depth - 4., 7. + along)
            } else {
                Vec3::new(12. + z, along - 4., 7. + depth)
            };
            assert!((m.volume - 48. * h).abs() < 1e-10);
            assert!((m.volume - 192.).abs() > 1e-6);
            assert!(m.centroid.distance(expected) < 1e-10);
            let e = b
                .edges
                .iter()
                .find(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
                .unwrap();
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                panic!("curved edge lost")
            };
            assert_eq!(curve.degree, 2);
            assert_eq!(curve.control_points[1].pos.z, 4. + eps / 2.);
            let d = tessellate(b, 0.02).unwrap();
            assert!(d.edge_segment_ids.contains(&e.id));
            assert!(d.triangle_face_ids.contains(&r.cut_faces[j]));
            // First plane and roof order has no semantic role; the capture
            // locates the actual topology and geometry by persistent IDs.
            let mut reordered = b.clone();
            reordered.faces.reverse();
            assert_eq!(volume_centroid(&reordered, TOL).unwrap(), m);
            let re = tessellate(&reordered, 0.02).unwrap();
            assert_eq!(re.edge_segment_ids, d.edge_segment_ids);
            assert_eq!(re.mesh.positions, d.mesh.positions);
            assert!(matches!(
                measure(b),
                Err(BrepV2Error::UnsupportedGeometry {
                    operation: "measure",
                    ..
                })
            ));
        }
    }
    let sphere = create_sphere(
        id("round"),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
    )
    .unwrap();
    let sm = measure(&sphere).unwrap();
    assert!((sm.volume - 32. * std::f64::consts::PI / 3.).abs() < 1e-12);
    assert!((sm.area - 16. * std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(volume_centroid(&sphere, TOL).unwrap().volume, sm.volume);
    let whole_sphere = tessellate(&sphere, 0.02).unwrap();
    // The stock full-sphere constructor uses two analytic hemispheres.
    let picked = whole_sphere
        .triangle_face_ids
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    let authored = sphere
        .faces
        .iter()
        .map(|face| &face.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(authored.len(), 2);
    assert_eq!(picked, authored);
    let rect = create_box(
        id("ordinary"),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        12.,
        4.,
    )
    .unwrap();
    assert_eq!(volume_centroid(&rect, TOL).unwrap().volume, 384.);
    assert_eq!(measure(&rect).unwrap().area, 352.);
    assert!(!tessellate(&rect, 0.02).unwrap().mesh.indices.is_empty());
}
