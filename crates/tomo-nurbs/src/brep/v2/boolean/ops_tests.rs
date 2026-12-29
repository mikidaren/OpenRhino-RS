use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::create_box,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    RigidPlacement,
};
use tomo_geom::Vec3;

const TOL: f64 = 1e-9;

fn host(id: &str, w: f64, l: f64, h: f64) -> BrepBodyV2 {
    create_box(
        BodyId(id.into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        w,
        l,
        h,
    )
    .unwrap()
}

fn prism(id: &str, points: &[[f64; 2]], base_z: f64, height: f64) -> BrepBodyV2 {
    prism_in_frame(id, points, Vec3::new(0., 0., base_z), height)
}

fn prism_in_frame(id: &str, points: &[[f64; 2]], origin: Vec3, height: f64) -> BrepBodyV2 {
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin,
                ..Plane::xy()
            },
            outer: (0..points.len())
                .map(|i| ProfileSegment::Line {
                    start: points[i],
                    end: points[(i + 1) % points.len()],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., height),
        TOL,
    )
    .unwrap()
}

fn raw_matches(source: &BrepBodyV2, out: &BrepBodyV2, e: &TopologyEvolution) {
    for p in &e.preserved {
        if p.from.body == source.id {
            assert!(keys(source).contains(&key(&p.from)));
        }
        assert!(keys(out).contains(&key(&p.to)));
    }
    for r in &e.created {
        assert!(keys(out).contains(&key(r)));
    }
}

fn oblique_tool(left: f64, top: f64) -> BrepBodyV2 {
    // Author the diagonal chart exactly. The raw displacement is
    // 16·(-q,q,0), not a rounded inverse projection of an integer leg.
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let d = 16. * q;
    let lo = top - d;
    let mut b = prism(
        "oblique-tool",
        &[[left, lo], [left + d, lo], [left, top]],
        -1.,
        6.,
    );
    let face = b.faces.iter_mut().find(|f| f.id.0 == "side:0:1").unwrap();
    let Surface3D::Plane { frame } = &mut face.surface else {
        panic!("not an authored plane")
    };
    frame.x_axis = Vec3::new(-q, q, 0.);
    frame.y_axis = Vec3::unit_z();
    frame.normal = Vec3::new(q, q, 0.);
    let old = face.domain.u.max;
    face.domain.u.max = 16.;
    let ring = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == face.outer_loop.as_ref())
        .unwrap();
    for c in b
        .coedges
        .iter_mut()
        .filter(|c| ring.coedges.contains(&c.id))
    {
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            panic!("bad chart")
        };
        for v in [start, end] {
            v[0] = if v[0] == old { 16. } else { 0. };
        }
    }
    b
}

#[test]
fn wave3_boolean_ops_rejects_lossy_oblique_result_charts() {
    let a = host("rectangular-workpiece", 6., 5., 4.);
    let unproved = prism("lossy-tool", &[[-2., -2.], [9., -2.], [-2., 9.]], -1., 6.);
    assert!(certify(&unproved, TOL).is_err());
    // x+y=7 crosses A exactly and tool charts are exact. But a cap
    // chart for this integer lattice can only lift those points by rounding
    // in the inherited split. That result is not admitted into Boolean.
    let b = oblique_tool(-4., 11.);
    let proof = certify(&b, TOL).unwrap();
    assert!(matches!(relation(&a, &b, &proof), Relation::SingleCut(_)));
    assert!(matches!(boolean_op(&a, &b, BooleanOpV2::Intersection, TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason.contains("exact authored chart lifts")));
}

#[test]
fn wave3_boolean_ops_nonbox_tool_single_support_intersection_and_difference() {
    let a = host("rectangular-workpiece", 6., 5., 4.);
    // B is genuinely triangular. Its diagonal and lower supports enclose
    // all of A; only its true finite x=4 face cuts the source. That yields
    // exactly (6−4)·5·4 and 4·5·4, without approximating oblique tool edges.
    let d = 16. * std::f64::consts::FRAC_1_SQRT_2;
    let b = oblique_tool(4., d - 4.);
    let witness = b.faces.iter().find(|f| {
        matches!(f.surface, Surface3D::Plane { frame } if frame.normal == -Vec3::unit_x() && frame.origin.x == 4.)
    }).unwrap();
    let a_before = serde_json::to_vec(&a).unwrap();
    let b_before = serde_json::to_vec(&b).unwrap();
    for (op, volume, sign) in [
        (BooleanOpV2::Intersection, 40., -1.),
        (BooleanOpV2::Difference, 80., 1.),
    ] {
        let result = boolean_op(&a, &b, op, TOL).unwrap();
        let [out] = result.bodies.as_slice() else {
            panic!("expected one connected convex result")
        };
        assert_eq!(out.id, a.id);
        assert!((measure(out).unwrap().volume - volume).abs() < 1e-10);
        assert!(out
            .vertices
            .iter()
            .all(|v| sign * (v.position.x - 4.) <= 0.));
        let origin = TopologyRef {
            body: b.id.clone(),
            entity: TopologyId::Face(witness.id.clone()),
        };
        let linked = result
            .evolution
            .preserved
            .iter()
            .find(|p| p.from == origin)
            .unwrap();
        let TopologyId::Face(id) = &linked.to.entity else {
            panic!("expected section face")
        };
        let cap = out.faces.iter().find(|f| &f.id == id).unwrap();
        let Surface3D::Plane { frame } = cap.surface else {
            panic!("expected exact planar section")
        };
        let oriented = if cap.orientation == Orientation::Forward {
            frame.normal
        } else {
            -frame.normal
        };
        assert!(oriented.x == sign && oriented.y == 0. && oriented.z == 0.);
        if op == BooleanOpV2::Difference {
            assert!(result.evolution.merged.is_empty());
            assert!(result.evolution.preserved.contains(&retain_body(&a)));
            assert!(result.evolution.deleted.contains(&retain_body(&b).from));
        } else {
            assert_eq!(result.evolution.merged, [parent_merge(&a, &b, out)]);
        }
        raw_matches(&a, out, &result.evolution);
    }
    assert_eq!(
        boolean_op(&a, &b, BooleanOpV2::Intersection, TOL).unwrap(),
        boolean_op(&b, &a, BooleanOpV2::Intersection, TOL).unwrap(),
    );
    assert_eq!(serde_json::to_vec(&a).unwrap(), a_before);
    assert_eq!(serde_json::to_vec(&b).unwrap(), b_before);
}

#[test]
fn wave3_boolean_ops_strict_void_and_disjoint_reuse_or_reverse_actual_owned_shells() {
    let a = host("host", 8., 6., 4.);
    let tool = prism("tool", &[[1., 1.], [3., 1.], [3., 3.], [1., 3.]], 1., 2.);
    let cavity = boolean_op(&a, &tool, BooleanOpV2::Difference, TOL).unwrap();
    let [out] = cavity.bodies.as_slice() else {
        panic!("expected one body containing both shells")
    };
    assert_eq!(
        out.shells.iter().map(|s| s.kind).collect::<Vec<_>>(),
        [ShellKind::Outer, ShellKind::Void]
    );
    let mass = measure(out).unwrap();
    assert!((mass.volume - 184.).abs() < 1e-10 && (mass.area - 232.).abs() < 1e-10);
    assert_eq!(
        cavity.evolution.preserved.len() + 1,
        keys(&a).len() + keys(&tool).len()
    );
    assert!(cavity.evolution.merged.is_empty() && cavity.evolution.created.is_empty());
    assert_eq!(cavity.evolution.deleted, [retain_body(&tool).from]);
    assert!(cavity.evolution.preserved.contains(&retain_body(&a)));
    assert_eq!(
        boolean_op(&a, &tool, BooleanOpV2::Union, TOL)
            .unwrap()
            .bodies,
        [a.clone()]
    );
    assert_eq!(
        boolean_op(&a, &tool, BooleanOpV2::Intersection, TOL)
            .unwrap()
            .bodies,
        [tool.clone()]
    );
    assert!(boolean_op(&tool, &a, BooleanOpV2::Difference, TOL)
        .unwrap()
        .bodies
        .is_empty());

    let away = prism("away", &[[9., 1.], [11., 1.], [11., 3.], [9., 3.]], 1., 2.);
    let u = boolean_op(&a, &away, BooleanOpV2::Union, TOL).unwrap();
    assert_eq!(u.bodies, [a.clone(), away.clone()]);
    assert_eq!(
        u.evolution.preserved.len(),
        keys(&a).len() + keys(&away).len()
    );
    assert!(boolean_op(&a, &away, BooleanOpV2::Intersection, TOL)
        .unwrap()
        .bodies
        .is_empty());
    assert_eq!(
        boolean_op(&a, &away, BooleanOpV2::Difference, TOL)
            .unwrap()
            .bodies,
        [a.clone()]
    );
    let tangent = prism(
        "contact",
        &[[8., 1.], [10., 1.], [10., 3.], [8., 3.]],
        1.,
        2.,
    );
    assert!(boolean_op(&a, &tangent, BooleanOpV2::Union, TOL).is_err());
    let nudge = 2_f64.powi(-31);
    let near = prism(
        "near-gap",
        &[
            [8. + nudge, 1.],
            [10. + nudge, 1.],
            [10. + nudge, 3.],
            [8. + nudge, 3.],
        ],
        1.,
        2.,
    );
    assert!(boolean_op(&a, &near, BooleanOpV2::Union, TOL).is_err());
    let mut coincident = a.clone();
    coincident.id = BodyId("same geometry different object".into());
    assert!(boolean_op(&a, &coincident, BooleanOpV2::Intersection, TOL).is_err());
}

fn cylinder_tool(id: &str, x0: f64, lo: f64, hi: f64) -> BrepBodyV2 {
    prism_in_frame(
        id,
        &[[x0 - 1., -3.], [3., -3.], [3., 5.], [x0 - 1., 5.]],
        Vec3::new(1., -1., lo),
        hi - lo,
    )
}

#[test]
fn wave3_boolean_ops_cylinder_finite_cut_preserves_analytic_geometry_and_ancestry() {
    use std::f64::consts::{PI, TAU};
    let mut a = crate::brep::v2::primitives::create_cylinder(
        BodyId("source-cylinder".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        8.,
    )
    .unwrap();
    // Shared rigid placement must remain external. The actual SSI, finite
    // classifier and analytic master/chart parameters all use body-local Z.
    a.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(32., -16., 4.),
        ..Plane::xy()
    })
    .unwrap();
    let original = serde_json::to_vec(&a).unwrap();
    let wall = axis_wall(&a).unwrap();
    let source_seam = a
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Line { .. }))
        .unwrap();
    for inside_lower in [true, false] {
        let mut b = if inside_lower {
            cylinder_tool("top-cut", -4., -2., 3.)
        } else {
            cylinder_tool("bottom-cut", -4., 3., 10.)
        };
        b.placement = a.placement;
        let tool_original = serde_json::to_vec(&b).unwrap();
        let cutter = b.faces.iter().find(|f| matches!(f.surface,
            Surface3D::Plane { frame } if frame.origin.z == 3. && frame.normal.x == 0. && frame.normal.y == 0.)
        ).unwrap();
        for op in [BooleanOpV2::Intersection, BooleanOpV2::Difference] {
            let inside = op == BooleanOpV2::Intersection;
            let lower = inside == inside_lower;
            let (lo, hi, rail_min, rail_max, expected_normal) = if lower {
                (0., 3., 0., 0.375, 1.)
            } else {
                (3., 8., 0.375, 1., -1.)
            };
            let result = boolean_op(&a, &b, op, TOL).unwrap();
            let [out] = result.bodies.as_slice() else {
                panic!("expected one analytic solid")
            };
            assert_eq!(out.id, a.id);
            assert_eq!(out.placement, a.placement);
            assert_eq!(out.shells[0].id, a.shells[0].id);
            assert_eq!(
                (
                    out.vertices.len(),
                    out.edges.len(),
                    out.faces.len(),
                    out.loops.len(),
                    out.coedges.len()
                ),
                (2, 3, 3, 3, 6)
            );
            let selected_wall = axis_wall(out).unwrap();
            assert_eq!(wall.id, selected_wall.id);
            assert_eq!(wall.surface, selected_wall.surface);
            assert_eq!(selected_wall.domain.u, ParameterRange { min: 0., max: TAU });
            assert_eq!(selected_wall.domain.v, ParameterRange { min: lo, max: hi });
            let seam = out.edges.iter().find(|e| e.id == source_seam.id).unwrap();
            assert_eq!(
                source_seam.curve, seam.curve,
                "never rebase the original LINE master"
            );
            assert_eq!(
                seam.domain,
                ParameterRange {
                    min: rail_min,
                    max: rail_max
                }
            );
            let m = measure(out).unwrap();
            assert!((m.volume - 4. * PI * (hi - lo)).abs() < 1e-10);
            assert!((m.area - (4. * PI * (hi - lo) + 8. * PI)).abs() < 1e-10);
            assert_eq!(m.centroid, Vec3::new(32., -16., 4. + (lo + hi) / 2.));
            assert_eq!(m.bounds.min, Vec3::new(30., -18., 4. + lo));
            assert_eq!(m.bounds.max, Vec3::new(34., -14., 4. + hi));

            let tool_face = face_handle(&b, &cutter.id);
            let cap_link = result
                .evolution
                .preserved
                .iter()
                .find(|p| p.from == tool_face)
                .unwrap();
            let cap = out
                .faces
                .iter()
                .find(|f| face_handle(out, &f.id) == cap_link.to)
                .unwrap();
            let Surface3D::Plane { frame } = cap.surface else {
                panic!("requires a real plane")
            };
            // The exact native cylinder disk chart intentionally differs
            // from the external cutter chart's corner-based origin.
            let Surface3D::Plane {
                frame: original_chart,
            } = cutter.surface
            else {
                panic!("not a real source plane")
            };
            assert_eq!(original_chart.origin, Vec3::new(1., -1., 3.));
            assert_eq!(frame.origin, Vec3::new(0., 0., 3.));
            assert_ne!(frame, original_chart);
            let normal = if cap.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            };
            assert_eq!(normal, Vec3::new(0., 0., expected_normal));
            let ring = out
                .loops
                .iter()
                .find(|l| Some(&l.id) == cap.outer_loop.as_ref())
                .unwrap();
            let [disk_use] = ring.coedges.as_slice() else {
                panic!("disk must own one exact circular trim")
            };
            let use3d = out.coedges.iter().find(|c| &c.id == disk_use).unwrap();
            let twin = out
                .coedges
                .iter()
                .find(|c| Some(&c.id) == use3d.twin.as_ref())
                .unwrap();
            assert_ne!(use3d.orientation, twin.orientation);
            assert_eq!(
                (use3d.edge.clone(), use3d.id.clone()),
                (twin.edge.clone(), twin.twin.clone().unwrap())
            );
            assert!(
                matches!(out.edges.iter().find(|e| e.id == use3d.edge).unwrap().curve, Curve3D::Circle { frame: f, radius: 2. } if f == frame)
            );
            assert!(
                matches!(use3d.pcurve, PCurve2D::Arc {center: [0., 0.], radius: 2., angles, ..} if angles.min == 0. && angles.max == TAU)
            );
            if inside {
                assert_eq!(result.evolution.merged, [parent_merge(&a, &b, out)]);
                assert_eq!(boolean_op(&b, &a, op, TOL).unwrap(), result);
            } else {
                assert!(
                    result.evolution.merged.is_empty()
                        && result.evolution.preserved.contains(&retain_body(&a))
                );
                assert!(result.evolution.deleted.contains(&retain_body(&b).from));
            }
            raw_matches(&a, out, &result.evolution);
            let mut drift = out.clone();
            let altered = drift
                .edges
                .iter_mut()
                .find(|e| e.id == source_seam.id)
                .unwrap();
            let Curve3D::Line { start, .. } = &mut altered.curve else {
                panic!("not authored LINE")
            };
            start.x = start.x.next_up();
            // The loose native fit can remain valid within one ulp; a
            // classifier must nevertheless refuse changed master anchors.
            validate::validate(&drift, TOL).unwrap();
            assert!(matches!(
                CertifiedSolid::from_body(&drift, TOL),
                Err(BrepV2Error::UnsupportedGeometry { .. })
            ));
        }
        assert_eq!(serde_json::to_vec(&b).unwrap(), tool_original);
    }
    assert_eq!(serde_json::to_vec(&a).unwrap(), original);
}

#[test]
fn wave3_boolean_ops_cylinder_keeps_finite_proof_and_rebases_non_dyadic_seam() {
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let a =
        crate::brep::v2::primitives::create_cylinder(BodyId("source-cylinder".into()), p, 2., 8.)
            .unwrap();
    let b = cylinder_tool("finite-tool", -4., -2., 3.);
    let tangency_band = cylinder_tool("near-cap-tool", -4., -2., 2_f64.powi(-31));
    assert!(matches!(
        boolean_op(&a, &tangency_band, BooleanOpV2::Intersection, TOL),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let infinite_circle_only = cylinder_tool("two-active-supports", -1., -2., 3.);
    assert!(matches!(
        boolean_op(&a, &infinite_circle_only, BooleanOpV2::Intersection, TOL),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert!(matches!(
        boolean_op(&a, &b, BooleanOpV2::Union, TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    assert!(matches!(
        boolean_op(&b, &a, BooleanOpV2::Difference, TOL),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    // A genuine cut at z=1 has old seam parameter 1/3, which is not
    // Binary64. Prove and store the exact selected LINE segment instead.
    let non_dyadic =
        crate::brep::v2::primitives::create_cylinder(BodyId("three-metre".into()), p, 2., 3.)
            .unwrap();
    let result = boolean_op(
        &non_dyadic,
        &cylinder_tool("non-dyadic", -4., -2., 1.),
        BooleanOpV2::Intersection,
        TOL,
    ).unwrap();
    let [out] = result.bodies.as_slice() else { panic!("one closed clipped cylinder") };
    validate::validate(out, TOL).unwrap();
    let m = crate::brep::v2::measure::measure(out).unwrap();
    let pi = std::f64::consts::PI;
    assert!((m.volume - 4. * pi).abs() < 1e-12);
    assert!((m.area - 12. * pi).abs() < 1e-12);
    assert_eq!(m.centroid, Vec3::new(0., 0., 0.5));
    let seam = out.edges.iter().find(|e| matches!(e.curve, Curve3D::Line { .. })).unwrap();
    assert_eq!(seam.curve, Curve3D::Line {
        start: Vec3::new(2., 0., 0.), end: Vec3::new(2., 0., 1.),
    });
    assert_eq!(seam.domain, UNIT);

}

#[test]
fn wave3_boolean_ops_real_three_support_partition_for_all_planar_operations() {
    let a = host("a-three-support", 8., 8., 8.);
    let b = prism(
        "b-three-support",
        &[[4., 2.], [12., 2.], [12., 18.], [4., 18.]],
        6.,
        8.,
    );
    let a_bytes = serde_json::to_vec(&a).unwrap();
    let b_bytes = serde_json::to_vec(&b).unwrap();
    // 8^3 and 8×16×8 overlap on [4,8]×[2,8]×[6,8].
    // Each operand has 3 actively cutting planes. Refuse single-cut
    // dispatch and check actual exact fraction ancestry in the result.
    assert!(matches!(
        relation(&a, &b, &certify(&b, TOL).unwrap()),
        Relation::Unresolved
    ));
    assert!(matches!(
        relation(&b, &a, &certify(&a, TOL).unwrap()),
        Relation::Unresolved
    ));
    assert!(!certify(&a, TOL)
        .unwrap()
        .strictly_separates(&certify(&b, TOL).unwrap())
        .unwrap());
    let samples = [
        Vec3::new(3., 4., 7.),  // A only
        Vec3::new(6., 5., 7.),  // both
        Vec3::new(10., 5., 7.), // B only
    ];
    for (op, volume, area, center, expected_b, expected_normal, x_at_y5_z7) in [
        (
            BooleanOpV2::Intersection,
            48.,
            88.,
            Vec3::new(6., 5., 7.),
            true,
            -1.,
            [4., 8.],
        ),
        (
            BooleanOpV2::Difference,
            464.,
            384.,
            Vec3::new(110. / 29., 113. / 29., 107. / 29.),
            false,
            1.,
            [0., 4.],
        ),
        (
            BooleanOpV2::Union,
            1488.,
            936.,
            Vec3::new(622. / 93., 251. / 31., 249. / 31.),
            true,
            -1.,
            [0., 12.],
        ),
    ] {
        let result = boolean_op(&a, &b, op, TOL).unwrap_or_else(|e| panic!("{op:?}: {e:?}"));
        let [out] = result.bodies.as_slice() else {
            panic!("{op:?} must be one connected exact shell")
        };
        assert_eq!(out.id, a.id);
        assert_eq!(out.placement, a.placement);
        assert_eq!(out.shells.len(), 1);
        assert!(out
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. })));
        let got = measure(out).unwrap();
        assert!((got.volume - volume).abs() < 1e-10, "{op:?}: {got:?}");
        assert!((got.area - area).abs() < 1e-10, "{op:?}: {got:?}");
        assert!((got.centroid - center).length() < 1e-10, "{op:?}: {got:?}");
        // Independent exact ray with fixed y=5,z=7: intersection of the
        // rectilinear material ranges, not merely same aggregate moments.
        let op_oracle = match op {
            BooleanOpV2::Intersection => [false, true, false],
            BooleanOpV2::Difference => [true, false, false],
            BooleanOpV2::Union => [true, true, true],
        };
        assert_eq!(
            samples.map(|p| x_at_y5_z7[0] < p.x && p.x < x_at_y5_z7[1]),
            op_oracle
        );
        let ray = cardinal_ray_endpoints(out, Vec3::new(0., 5., 7.), Vec3::unit_x());
        assert_eq!(ray, x_at_y5_z7, "{op:?}");

        let b_face = b
            .faces
            .iter()
            .find(|f| match f.surface {
                Surface3D::Plane { frame } => {
                    frame.origin.x == 4. && frame.normal == -Vec3::unit_x()
                }
                _ => false,
            })
            .unwrap();
        // One real opposite face has actual descendant cap patches. For
        // I/D these bound the interior intersection, with opposite senses.
        let b_owner = face_handle(&b, &b_face.id);
        let evo = &result.evolution;
        let descendants = evo
            .preserved
            .iter()
            .filter(|p| p.from == b_owner)
            .map(|p| &p.to)
            .chain(
                evo.split
                    .iter()
                    .filter(|s| s.from == b_owner)
                    .flat_map(|s| s.into.iter()),
            )
            .collect::<Vec<_>>();
        assert!(!descendants.is_empty());
        for q in descendants {
            let found = out
                .faces
                .iter()
                .find(|f| face_handle(out, &f.id) == *q)
                .unwrap();
            let Surface3D::Plane { frame } = found.surface else {
                panic!("needs actual planar source descendant")
            };
            let n = if found.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            };
            assert_eq!(frame.origin.x, 4.);
            assert_eq!(n.x, expected_normal);
        }
        let carries_a = evo.preserved.iter().any(|p| p.from == retain_body(&a).from)
            || evo
                .merged
                .iter()
                .any(|m| m.from.contains(&retain_body(&a).from));
        let carries_b = evo.preserved.iter().any(|p| p.from == retain_body(&b).from)
            || evo
                .merged
                .iter()
                .any(|m| m.from.contains(&retain_body(&b).from));
        assert!(carries_a);
        assert_eq!(carries_b, expected_b);
        if op == BooleanOpV2::Difference {
            assert!(evo.deleted.contains(&retain_body(&b).from));
        } else {
            assert_eq!(result, boolean_op(&b, &a, op, TOL).unwrap());
        }
        if op != BooleanOpV2::Intersection {
            assert!(evo
                .split
                .iter()
                .any(|s| matches!(s.from.entity, TopologyId::Face(_))));
        }
        raw_matches(&a, out, evo);
    }
    assert_eq!(serde_json::to_vec(&a).unwrap(), a_bytes);
    assert_eq!(serde_json::to_vec(&b).unwrap(), b_bytes);
}

fn cardinal_ray_endpoints(body: &BrepBodyV2, sample: Vec3, axis: Vec3) -> Vec<f64> {
    // For the independently known rectilinear fixture, intersect each
    // actual X-face polygon in its own authored chart (no AABB guessing).
    let mut hits = Vec::new();
    for f in &body.faces {
        let Surface3D::Plane { frame: p } = f.surface else {
            panic!("fixture expects an owned planar chart")
        };
        if p.normal.dot(axis).abs() != 1. {
            continue;
        }
        let t = (p.origin - sample).dot(axis);
        let q = sample + axis * t - p.origin;
        let [u, v] = [q.dot(p.x_axis), q.dot(p.y_axis)];
        let ring = body
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .unwrap();
        let mut inside = false;
        for id in &ring.coedges {
            let c = body.coedges.iter().find(|q| &q.id == id).unwrap();
            let PCurve2D::Line {
                start: [u0, v0],
                end: [u1, v1],
                ..
            } = c.pcurve
            else {
                panic!("not a linear polygon")
            };
            if (v0 > v) != (v1 > v) && u < u0 + (u1 - u0) * (v - v0) / (v1 - v0) {
                inside = !inside;
            }
        }
        if inside {
            hits.push(t);
        }
    }
    hits.sort_by(f64::total_cmp);
    hits
}

#[test]
fn wave3_boolean_ops_generic_planar_tool_opens_both_ends_without_a_void_shell() {
    let a = host("through-host", 8., 8., 8.);
    // Orthogonal cutter is much longer than the material. The chosen
    // dyadic source intervals stay exactly representable when re-clipped.
    let tool = prism(
        "through-tool",
        &[[2., 2.], [4., 2.], [4., 5.], [2., 5.]],
        -16.,
        32.,
    );
    let q = boolean_op(&a, &tool, BooleanOpV2::Difference, TOL).unwrap();
    let [body] = q.bodies.as_slice() else {
        panic!("requires one through-opened body")
    };
    let [shell] = body.shells.as_slice() else {
        panic!("a tunnel is not a detached void shell")
    };
    assert_eq!(shell.kind, ShellKind::Outer);
    assert_eq!(
        body.vertices.len() as isize - body.edges.len() as isize
            + body
                .faces
                .iter()
                .map(|f| 1 - f.inner_loops.len() as isize)
                .sum::<isize>(),
        0
    );
    let m = measure(body).unwrap();
    assert!((m.volume - 464.).abs() < 1e-10, "{m:?}");
    assert!((m.area - 452.).abs() < 1e-10, "{m:?}");
    assert!(
        (m.centroid - Vec3::new(119. / 29., 235. / 58., 4.)).length() < 1e-10,
        "{m:?}"
    );
    let z = Vec3::unit_z();
    assert!(cardinal_ray_endpoints(body, Vec3::new(3., 3., 0.), z).is_empty());
    assert_eq!(
        cardinal_ray_endpoints(body, Vec3::new(7., 7., 0.), z),
        [0., 8.]
    );
    assert!(q.evolution.deleted.contains(&retain_body(&tool).from));
    let cutter_wall_links = q
        .evolution
        .preserved
        .iter()
        .filter(|p| p.from.body == tool.id && matches!(p.from.entity, TopologyId::Face(_)))
        .count()
        + q.evolution
            .split
            .iter()
            .filter(|p| p.from.body == tool.id && matches!(p.from.entity, TopologyId::Face(_)))
            .count();
    assert_eq!(
        cutter_wall_links, 4,
        "finite cut derives exactly four inward tool walls"
    );
}
