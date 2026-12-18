use super::super::super::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};
use super::*;

const T: f64 = 1e-9;
fn polygon(input: &[[f64; 2]]) -> BrepBodyV2 {
    create_planar_srf(
        BodyId("authored-section-source".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..input.len())
                .map(|i| ProfileSegment::Line {
                    start: input[i],
                    end: input[(i + 1) % input.len()],
                })
                .collect(),
            holes: vec![],
        },
        T,
    )
    .unwrap()
}
fn profile() -> BrepBodyV2 {
    polygon(&[
        [-2., 0.],
        [0., -2.],
        [4., -2.],
        [6., 0.],
        [4., 4.],
        [0., 4.],
    ])
}
fn trace(
    fragment: &ConvexPlanarFragment,
    name: &str,
    origin: Uv,
    uv_direction: Uv,
) -> PlanarLineTrace {
    let lhs = fragment.owner().clone();
    let rhs = qualified(
        &BodyId("opposite".into()),
        TopologyId::Face(FaceId(name.into())),
    );
    PlanarLineTrace {
        key: SectionKey {
            first: lhs.clone(),
            second: rhs,
            branch: 0,
        },
        owner: lhs,
        origin: Vec3::new(origin[0], origin[1], 0.),
        direction: Vec3::new(uv_direction[0], uv_direction[1], 0.),
        uv_origin: origin,
        uv_direction,
    }
}

#[test]
fn authored_convex_trim_preserves_full_rows_and_both_absolute_directed_intervals() {
    let mut body = profile();
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(20., -1., 3.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let target = body
        .edges
        .iter_mut()
        .find(|e| {
            matches!(e.curve, Curve3D::Line { start, end }
                if start == Vec3::new(0.,-2.,0.) && end == Vec3::new(4.,-2.,0.)
            )
        })
        .unwrap();
    target.curve = Curve3D::Line {
        start: Vec3::new(-2., -2., 0.),
        end: Vec3::new(6., -2., 0.),
    };
    target.domain = ParameterRange {
        min: 0.25,
        max: 0.75,
    };
    let owner = target.id.clone();
    for c in &mut body.coedges {
        let PCurve2D::Line { domain, .. } = &mut c.pcurve else {
            panic!("source trim");
        };
        *domain = ParameterRange { min: 2., max: 6. };
    }
    let source = ConvexPlanarFragment::from_body(&body, &body.faces[0].id, T).unwrap();
    let line = trace(&source, "x-plane", [2., 0.], [0., 2.]);
    let TrimSplit::Across {
        left,
        right,
        section,
    } = split_convex_planar_fragment(&source, &line, T).unwrap()
    else {
        panic!("strict split");
    };
    assert_eq!(
        section,
        DirectedInterval {
            start: -1.,
            end: 2.
        }
    );
    assert_eq!(left.placement(), body.placement);
    assert_eq!(right.placement(), body.placement);
    assert!(left.uses().iter().all(|u| u.start.point.x <= 2.));
    assert!(right.uses().iter().all(|u| u.start.point.x >= 2.));
    let l = left.uses().last().unwrap();
    let r = right.uses().last().unwrap();
    assert_eq!(l.rail, RailKey::Section(line.key));
    assert_eq!(l.start, r.end);
    assert_eq!(l.end, r.start);
    assert_eq!(l.interval, r.interval.reverse());
    let source_master = RailKey::Authored(qualified(&body.id, TopologyId::Edge(owner)));
    let a = left
        .uses()
        .iter()
        .find(|u| u.rail == source_master)
        .unwrap();
    let z = right
        .uses()
        .iter()
        .find(|u| u.rail == source_master)
        .unwrap();
    // Source face is Forward; the same absolute original master intervals survive.
    assert_eq!(
        a.interval,
        DirectedInterval {
            start: 0.25,
            end: 0.5
        }
    );
    assert_eq!(
        z.interval,
        DirectedInterval {
            start: 0.5,
            end: 0.75
        }
    );
    assert_eq!(a.uv().2, ParameterRange { min: 2., max: 4. });
    assert_eq!(z.uv().2, ParameterRange { min: 4., max: 6. });
    let retained = left
        .uses()
        .iter()
        .find(|u| u.start.point.x < 0. && u.end.point.x <= 0.)
        .unwrap();
    let authored = source
        .uses()
        .iter()
        .find(|u| u.rail == retained.rail)
        .unwrap();
    assert_eq!(retained, authored);
    assert_eq!(
        serde_json::to_vec(&retained.pcurve).unwrap(),
        serde_json::to_vec(&authored.pcurve).unwrap()
    );
}

#[test]
fn already_cut_fragment_can_transfer_previous_section_ancestry() {
    let b = profile();
    let source = ConvexPlanarFragment::from_body(&b, &b.faces[0].id, T).unwrap();
    let axis = trace(&source, "first-section", [2., 0.], [0., 2.]);
    let previous = RailKey::Section(axis.key.clone());
    let TrimSplit::Across { left: fragment, .. } =
        split_convex_planar_fragment(&source, &axis, T).unwrap()
    else {
        panic!("first split");
    };
    let cut = trace(&fragment, "next-section", [0., 1.], [2., 0.]);
    let TrimSplit::Across {
        left,
        right,
        section,
    } = split_convex_planar_fragment(&fragment, &cut, T).unwrap()
    else {
        panic!("second split");
    };
    assert_eq!(
        section,
        DirectedInterval {
            start: -0.75,
            end: 1.
        }
    );
    for arm in [left, right] {
        let inherited = arm.uses().iter().find(|u| u.rail == previous).unwrap();
        assert!(inherited.authored_use.is_none());
        assert!(
            matches!(inherited.start.origin, VertexOrigin::OnRail { ref rail, parameter }
            if rail == &previous && parameter == 0.5)
                || matches!(inherited.end.origin, VertexOrigin::OnRail { ref rail, parameter }
            if rail == &previous && parameter == 0.5)
        );
    }
}

#[test]
fn source_owner_tangency_inexact_transfer_and_nonconvexity_fail_closed() {
    let b = profile();
    let source = ConvexPlanarFragment::from_body(&b, &b.faces[0].id, T).unwrap();
    let mut wrong = trace(&source, "wrong-owner", [2., 0.], [0., 1.]);
    wrong.owner = wrong.key.second.clone();
    assert!(matches!(
        split_convex_planar_fragment(&source, &wrong, T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    for x in [0., 4.] {
        assert!(
            matches!(split_convex_planar_fragment(&source, &trace(&source, "vertex", [x,0.],[0.,1.]), T),
            Err(BrepV2Error::UnsupportedDegeneracy { operation: OP, reason }) if reason.contains("vertex"))
        );
    }
    assert_eq!(
        split_convex_planar_fragment(&source, &trace(&source, "miss", [9., 0.], [0., 1.]), T)
            .unwrap(),
        TrimSplit::OneSide(ChartSide::Left)
    );
    let b = polygon(&[[0., 0.], [3., 0.], [0., 3.]]);
    let s = ConvexPlanarFragment::from_body(&b, &b.faces[0].id, T).unwrap();
    assert!(
        matches!(split_convex_planar_fragment(&s, &trace(&s, "non-dyadic", [1.,0.],[0.,1.]), T),
        Err(BrepV2Error::UnsupportedDegeneracy { operation: OP, reason }) if reason.contains("exact shared"))
    );
    let b = polygon(&[[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]]);
    assert!(
        matches!(ConvexPlanarFragment::from_body(&b, &b.faces[0].id, T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason.contains("strictly convex"))
    );
}

#[test]
fn certified_chart_arc_restriction_never_rephases_the_master() {
    let authored = PCurve2D::Arc {
        center: [-0., 5.],
        radius: 0.625,
        angles: ParameterRange { min: 5., max: 9. },
        reversed: true,
    };
    let actual =
        restrict_authored_parameter_trim(&authored, DirectedInterval { start: 8., end: 6. })
            .unwrap();
    let PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    } = actual
    else {
        panic!("analytic arc");
    };
    assert_eq!(center[0].to_bits(), (-0.0f64).to_bits());
    assert_eq!(radius, 0.625);
    assert_eq!(angles, ParameterRange { min: 6., max: 8. });
    assert!(reversed);
    assert!(restrict_authored_parameter_trim(
        &authored,
        DirectedInterval {
            start: 9.5,
            end: 6.
        }
    )
    .is_err());
}
