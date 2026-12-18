use super::*;
use std::collections::BTreeSet;

fn id() -> BodyId {
    BodyId("solid-A".into())
}
fn placement() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn samples() -> [BrepBodyV2; 5] {
    let p = placement();
    [
        create_box(id(), p, 2., 3., 4.).unwrap(),
        create_cylinder(id(), p, 2., 3.).unwrap(),
        create_cone(id(), p, 2., 3.).unwrap(),
        create_sphere(id(), p, 2.).unwrap(),
        create_torus(id(), p, 3., 2.).unwrap(),
    ]
}
fn uv_at(trim: &PCurve2D, s: f64) -> [f64; 2] {
    match *trim {
        PCurve2D::Line { start, end, .. } => [
            start[0] + (end[0] - start[0]) * s,
            start[1] + (end[1] - start[1]) * s,
        ],
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let t = angles.min + (angles.max - angles.min) * if reversed { 1. - s } else { s };
            [center[0] + radius * t.cos(), center[1] + radius * t.sin()]
        }
        _ => panic!("unexpected trim on primitive"),
    }
}
fn dir(f: Plane, angle: f64) -> Vec3 {
    f.x_axis * angle.cos() + f.y_axis * angle.sin()
}
fn at(surface: &Surface3D, [u, v]: [f64; 2]) -> Vec3 {
    match *surface {
        Surface3D::Plane { frame: f } => f.origin + f.x_axis * u + f.y_axis * v,
        Surface3D::Cylinder {
            frame: f,
            radius: r,
        } => f.origin + dir(f, u) * r + f.normal * v,
        Surface3D::Cone {
            apex_frame: f,
            semi_angle: a,
        } => f.origin + dir(f, u) * (v * a.tan()) + f.normal * v,
        Surface3D::Sphere {
            frame: f,
            radius: r,
        } => f.origin + dir(f, u) * (r * v.cos()) + f.normal * (r * v.sin()),
        Surface3D::Torus {
            frame: f,
            major_radius: r,
            minor_radius: q,
        } => f.origin + dir(f, u) * (r + q * v.cos()) + f.normal * (q * v.sin()),
        _ => panic!("expected analytic primitive face"),
    }
}
fn edge_at(edge: &Edge, s: f64) -> Vec3 {
    let t = edge.domain.min + (edge.domain.max - edge.domain.min) * s;
    match edge.curve {
        Curve3D::Line { start, end } => start + (end - start) * t,
        Curve3D::Circle {
            frame: f,
            radius: r,
        } => f.origin + dir(f, t) * r,
        _ => panic!("expected line or circle on primitive"),
    }
}

#[test]
fn primitive_shells_have_closed_opposite_uses_and_expected_euler_characteristic() {
    for (b, (vc, ec, fc, chi)) in samples().iter().zip([
        (8, 12, 6, 2),
        (2, 3, 3, 2),
        (2, 2, 2, 2),
        (1, 1, 2, 2),
        (1, 2, 1, 0),
    ]) {
        assert_eq!(
            (b.vertices.len(), b.edges.len(), b.faces.len()),
            (vc, ec, fc)
        );
        assert_eq!(vc as isize - ec as isize + fc as isize, chi);
        assert_eq!(b.shells.len(), 1);
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        assert_eq!(b.shells[0].faces.len(), fc);
        assert_eq!(b.coedges.len(), 2 * ec);
        let mut all = BTreeSet::new();
        for face in &b.faces {
            let l = b
                .loops
                .iter()
                .find(|l| Some(&l.id) == face.outer_loop.as_ref())
                .unwrap();
            let mut chain = vec![];
            for cid in &l.coedges {
                assert!(all.insert(cid));
                let c = b.coedges.iter().find(|c| &c.id == cid).unwrap();
                let twin = b
                    .coedges
                    .iter()
                    .find(|d| Some(&d.id) == c.twin.as_ref())
                    .unwrap();
                assert_eq!(twin.twin.as_ref(), Some(cid));
                assert_eq!(twin.edge, c.edge);
                assert_ne!(twin.orientation, c.orientation);
                let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
                chain.push(if c.orientation == Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                });
            }
            assert!(!chain.is_empty());
            for i in 0..chain.len() {
                assert_eq!(chain[i].1, chain[(i + 1) % chain.len()].0);
            }
        }
        assert_eq!(all.len(), b.coedges.len());
    }
}

#[test]
fn primitive_directed_uv_boundaries_lift_to_native_curve_including_seams_and_poles() {
    for b in samples() {
        for f in &b.faces {
            let l = b
                .loops
                .iter()
                .find(|l| Some(&l.id) == f.outer_loop.as_ref())
                .unwrap();
            for cid in &l.coedges {
                let c = b.coedges.iter().find(|c| &c.id == cid).unwrap();
                let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
                for s in [0., 0.125, 0.31, 0.5, 0.83, 1.] {
                    let uv = uv_at(&c.pcurve, s);
                    let p = at(&f.surface, uv);
                    let q = edge_at(e, if c.orientation == Forward { s } else { 1. - s });
                    assert!(
                        p.distance(q) < 1e-12,
                        "{:?} {:?}: {:?} ≠ {:?}",
                        f.id,
                        cid,
                        p,
                        q
                    );
                    if s == 0. || s == 1. {
                        let vertex = if (s == 0.) == (c.orientation == Forward) {
                            &e.start
                        } else {
                            &e.end
                        };
                        assert!(
                            q.distance(
                                b.vertices
                                    .iter()
                                    .find(|v| &v.id == vertex)
                                    .unwrap()
                                    .position
                            ) < 1e-12
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn primitive_oriented_face_normals_agree_with_known_solid_interiors() {
    for (i, b) in samples().iter().enumerate() {
        for f in &b.faces {
            let u = (f.domain.u.max + f.domain.u.min) * 0.5;
            let v = (f.domain.v.max + f.domain.v.min) * 0.5;
            let h = 1e-5;
            let pu = at(&f.surface, [u + h, v]) - at(&f.surface, [u - h, v]);
            let pv = at(&f.surface, [u, v + h]) - at(&f.surface, [u, v - h]);
            let n = pu.cross(pv) * if f.orientation == Forward { 1. } else { -1. };
            let interior = match i {
                0 => Vec3::new(1., 1.5, 2.),
                1 | 2 => Vec3::new(0., 0., 1.),
                3 => Vec3::zero(),
                4 => Vec3::new(3. * u.cos(), 3. * u.sin(), 0.),
                _ => unreachable!(),
            };
            assert!(n.dot(at(&f.surface, [u, v]) - interior) > 0.);
        }
    }
}

#[test]
fn primitive_topology_is_dimension_independent_and_local_under_placement() {
    let pose = RigidPlacement::try_from(frame(
        Vec3::new(17., -21., 8.),
        Vec3::unit_z(),
        Vec3::unit_x(),
    ))
    .unwrap();
    let b = create_box(id(), placement(), 2., 3., 4.).unwrap();
    let transformed = create_box(id(), pose, 2., 3., 4.).unwrap();
    assert_eq!(transformed.vertices, b.vertices);
    assert_eq!(transformed.faces, b.faces);
    assert_eq!(transformed.placement, pose);
    assert_eq!(
        pose.world_point(b.vertices[7].position).unwrap(),
        Vec3::new(20., -17., 10.)
    );
    let larger = create_box(id(), pose, 5., 6., 7.).unwrap();
    assert_eq!(larger.shells, transformed.shells);
    assert_eq!(larger.loops, transformed.loops);
    assert_eq!(
        larger
            .edges
            .iter()
            .map(|e| (&e.id, &e.start, &e.end))
            .collect::<Vec<_>>(),
        b.edges
            .iter()
            .map(|e| (&e.id, &e.start, &e.end))
            .collect::<Vec<_>>()
    );
}
#[test]
fn primitive_rejects_nonfinite_degenerate_or_unrepresentable_input() {
    let p = placement();
    for a in [0., -1., f64::NAN, f64::INFINITY] {
        assert!(matches!(
            create_box(id(), p, 2., a, 4.),
            Err(BrepV2Error::InvalidParameter { field: "dy", .. })
        ));
        assert!(matches!(
            create_cylinder(id(), p, 1., a),
            Err(BrepV2Error::InvalidParameter {
                field: "height",
                ..
            })
        ));
        assert!(matches!(
            create_cone(id(), p, a, 3.),
            Err(BrepV2Error::InvalidParameter {
                field: "radius",
                ..
            })
        ));
        assert!(matches!(
            create_sphere(id(), p, a),
            Err(BrepV2Error::InvalidParameter {
                field: "radius",
                ..
            })
        ));
        assert!(matches!(
            create_torus(id(), p, 2., a),
            Err(BrepV2Error::InvalidParameter {
                field: "minor_radius",
                ..
            })
        ));
    }
    assert!(matches!(
        create_box(BodyId(" ".into()), p, 1., 1., 1.),
        Err(BrepV2Error::InvalidParameter { field: "id", .. })
    ));
    for (r, q) in [(1., 1.), (0.5, 1.), (1e100, 1.)] {
        assert!(matches!(
            create_torus(id(), p, r, q),
            Err(BrepV2Error::UnsupportedDegeneracy {
                operation: "create_torus",
                ..
            })
        ));
    }
    assert!(matches!(
        create_cone(id(), p, 1e18, 1.),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "create_cone",
            ..
        })
    ));
    assert!(matches!(
        create_sphere(id(), p, 1e-250),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "create_sphere",
            ..
        })
    ));
}

#[test]
fn primitive_all_five_pass_kernel_validator_without_repair() {
    for body in samples() {
        let serialized = serde_json::to_vec(&body).unwrap();
        for tol in [1e-7, 1e-9] {
            super::super::validate::validate(&body, tol)
                .unwrap_or_else(|e| panic!("failed {:?} at {tol}: {e}", body.faces[0].surface));
        }
        assert_eq!(serde_json::to_vec(&body).unwrap(), serialized);
    }
}

#[test]
fn primitive_cone_persisted_angle_matches_positive_quadrant_reference() {
    let mut fingerprint = 0xcbf2_9ce4_8422_2325u64;
    for i in 1..=1000 {
        let r = 0.5 + ((i * 971) % 127) as f64 / 32.;
        let h = 2. + ((i * 599) % 131) as f64 / 32.;
        let angle = cone_semi_angle(r, h);
        for byte in angle.to_le_bytes() {
            fingerprint = (fingerprint ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        let reference = r.atan2(h);
        assert!(
            angle.to_bits().abs_diff(reference.to_bits()) <= 6,
            "({r},{h}): {angle}, {reference}"
        );
        assert!((angle.tan() * h - r).abs() <= 12. * f64::EPSILON * r);
    }
    // Recorded from independently executed native and wasm32 Rust kernels.
    assert_eq!(fingerprint, 0x75bc_4ffe_c2c5_8151);
    for (r, h) in [(1e-10, 1.), (1e-4, 1e6), (1000., 1.), (1e4, 0.1)] {
        let b = create_cone(id(), placement(), r, h).unwrap();
        let Surface3D::Cone { semi_angle, .. } = b.faces[0].surface else {
            panic!("not an analytic cone");
        };
        let residual = (h * semi_angle.tan() - r).abs();
        assert!(
            residual <= 1e-9 * r,
            "base mismatch {residual} on r={r},h={h}"
        );
    }
    assert_eq!(cone_semi_angle(3., 3.), std::f64::consts::FRAC_PI_4);
    let p = placement();
    assert!(create_cone(id(), p, 1000., 1.).is_ok());
    assert!(matches!(
        create_cone(id(), p, 1e8, 1.),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}
