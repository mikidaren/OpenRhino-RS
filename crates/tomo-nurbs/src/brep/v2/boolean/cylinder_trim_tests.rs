use super::super::super::{
    primitives::create_cylinder,
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
};
use super::super::ssi_analytic::{intersect_supports, SupportIntersection};
use super::*;

const T: f64 = 1e-9;

fn placement() -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(20., -1., 3.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap()
}

fn cut(id: &str, frame: Plane) -> BrepBodyV2 {
    let corners = [[-7., -7.], [7., -7.], [7., 7.], [-7., 7.]];
    let mut body = create_planar_srf(
        BodyId(id.into()),
        &PlanarProfile {
            frame,
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        T,
    )
    .unwrap();
    body.placement = placement();
    body
}
fn at(z: f64) -> Plane {
    Plane {
        origin: Vec3::new(0., 0., z),
        ..Plane::xy()
    }
}

fn authored_wall(phase: f64) -> (BrepBodyV2, FaceId) {
    let mut b = create_cylinder(BodyId("owned-shifted-chart".into()), placement(), 5., 4.).unwrap();
    let u = ParameterRange {
        min: phase,
        max: phase + TAU,
    };
    let i = b
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap();
    let wall = &mut b.faces[i];
    let Surface3D::Cylinder { frame, .. } = &mut wall.surface else {
        panic!("wall");
    };
    // The stored chart starts at z=-2, while the actual finite wall starts at z=0.
    frame.origin.z = -2.;
    wall.domain.u = u;
    wall.domain.v = ParameterRange { min: 2., max: 6. };
    let (s, c) = if phase == FRAC_PI_2 {
        (1., 0.)
    } else {
        phase.sin_cos()
    };
    for p in &mut b.vertices {
        p.position.x = 5. * c;
        p.position.y = 5. * s;
    }
    for e in &mut b.edges {
        match &mut e.curve {
            Curve3D::Circle { .. } => e.domain = u,
            Curve3D::Line { start, end } => {
                *start = Vec3::new(5. * c, 5. * s, -2.);
                *end = Vec3::new(5. * c, 5. * s, 6.);
                e.domain = ParameterRange {
                    min: 0.25,
                    max: 0.75,
                };
            }
            _ => panic!("source cylinder"),
        }
    }
    for co in &mut b.coedges {
        match &mut co.pcurve {
            PCurve2D::Arc { angles, .. } => *angles = u,
            PCurve2D::Line { start, end, domain } => {
                let (au, zu) = (start[0], end[0]);
                start[0] = if au == 0. { u.min } else { u.max };
                end[0] = if zu == 0. { u.min } else { u.max };
                start[1] += 2.;
                end[1] += 2.;
                *domain = if au != zu {
                    ParameterRange { min: 6., max: 10. }
                } else if au == TAU {
                    ParameterRange { min: 2., max: 10. }
                } else {
                    ParameterRange { min: 4., max: 12. }
                };
            }
            _ => panic!("source cylinder"),
        }
    }
    let id = wall.id.clone();
    b.loops
        .iter_mut()
        .find(|l| Some(&l.id) == wall.outer_loop.as_ref())
        .unwrap()
        .coedges
        .rotate_left(2);
    b.faces.reverse();
    b.edges.reverse();
    b.coedges.reverse();
    super::super::super::validate::validate(&b, T).unwrap();
    (b, id)
}
fn one(result: SupportIntersection) -> SsiBranch {
    let SupportIntersection::Transverse(mut b) = result else {
        panic!("not a transverse branch");
    };
    assert_eq!(b.len(), 1);
    b.pop().unwrap()
}
fn section(b: &BrepBodyV2, id: &FaceId, p: &BrepBodyV2) -> SsiBranch {
    one(intersect_supports(b, id, p, &p.faces[0].id).unwrap())
}

#[test]
fn cylinder_trim_keeps_unwrapped_actual_seams_and_retains_original_rims() {
    let (b, id) = authored_wall(FRAC_PI_2);
    let src = b.clone();
    let p = cut("actual-perpendicular-cutter", at(1.));
    let curve = section(&b, &id, &p);
    let out = split_cylinder_wall(&b, &id, &curve, 0, T).unwrap();
    assert_eq!(b, src);
    let swapped = one(intersect_supports(&p, &p.faces[0].id, &b, &id).unwrap());
    let reverse_order = split_cylinder_wall(&b, &id, &swapped, 0, T).unwrap();
    assert_eq!(out.section.master(), reverse_order.section.master());
    assert_eq!(out.section.seam(), reverse_order.section.seam());
    let u = ParameterRange {
        min: FRAC_PI_2,
        max: FRAC_PI_2 + TAU,
    };
    assert_eq!(out.section.u_range(), u);
    assert_eq!(out.section.axial(), 3.);
    assert_eq!(
        out.section.master(),
        &Curve3D::Circle {
            frame: at(1.),
            radius: 5.
        }
    );
    assert_eq!(out.section.seam().point, Vec3::new(0., 5., 1.));
    assert_eq!(out.section.plane_owner().body, p.id);
    let source = source_wall(&b, &id, T).unwrap().0;
    assert_eq!(
        out.below.slot(WallSlot::LowerRim),
        source.slot(WallSlot::LowerRim)
    );
    assert_eq!(
        out.above.slot(WallSlot::UpperRim),
        source.slot(WallSlot::UpperRim)
    );
    for (piece, v) in [
        (&out.below, ParameterRange { min: 2., max: 3. }),
        (&out.above, ParameterRange { min: 3., max: 6. }),
    ] {
        assert_eq!(piece.domain(), SurfaceDomain { u, v });
        assert_eq!(piece.source_loop(), source.source_loop());
        assert_eq!(piece.placement(), b.placement);
        assert!(piece
            .uses()
            .iter()
            .map(|c| c.slot)
            .eq(source.uses().iter().map(|c| c.slot)));
        for side in [WallSlot::SeamHi, WallSlot::SeamLo] {
            let next = piece.slot(side);
            let old = source.slot(side);
            assert_eq!(next.rail, old.rail);
            assert_eq!(next.authored_use, old.authored_use);
            assert_eq!(next.authored_twin, old.authored_twin);
            assert_eq!(next.master, old.master);
            assert!(next.interval.start == 0.375 || next.interval.end == 0.375);
        }
    }
    assert_eq!(
        out.below.slot(WallSlot::SeamHi).uv().2,
        ParameterRange { min: 2., max: 4. }
    );
    assert_eq!(
        out.below.slot(WallSlot::SeamLo).uv().2,
        ParameterRange { min: 10., max: 12. }
    );
    assert_eq!(
        out.above.slot(WallSlot::SeamHi).uv().2,
        ParameterRange { min: 4., max: 10. }
    );
    assert_eq!(
        out.above.slot(WallSlot::SeamLo).uv().2,
        ParameterRange { min: 4., max: 10. }
    );
    let lo = out.below.slot(WallSlot::UpperRim);
    let hi = out.above.slot(WallSlot::LowerRim);
    assert_eq!(lo.rail, RailKey::Section(out.section.key().clone()));
    assert_eq!(lo.rail, hi.rail);
    assert_eq!(
        lo.interval,
        DirectedInterval {
            start: u.max,
            end: u.min
        }
    );
    assert_eq!(
        hi.interval,
        DirectedInterval {
            start: u.min,
            end: u.max
        }
    );
    assert!(lo.start == hi.end && lo.end == hi.start);
}

#[test]
fn cylinder_trim_rejects_tilts_and_outside_or_near_rim_circles() {
    let (b, id) = authored_wall(FRAC_PI_2);
    for (height, outside) in [(5., true), (0., false), (4. - 2f64.powi(-34), false)] {
        let p = cut("finite-axial-negative", at(height));
        let result = split_cylinder_wall(&b, &id, &section(&b, &id, &p), 0, T);
        if outside {
            assert!(
                matches!(result, Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason })
                if reason == "SSI circle lies outside the finite wall")
            );
        } else {
            assert!(
                matches!(result, Err(BrepV2Error::UnsupportedDegeneracy { operation: OP, reason })
                if reason.contains("wall rim"))
            );
        }
    }
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let p = cut(
        "actual-ellipse",
        Plane {
            origin: Vec3::unit_z(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::new(0., q, q),
            normal: Vec3::new(0., -q, q),
        },
    );
    assert!(matches!(
        split_cylinder_wall(&b, &id, &section(&b, &id, &p), 0, T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason })
            if reason == "SSI chart is not a perpendicular constant-V cut"
    ));
}

#[test]
fn cylinder_trim_requires_owner_phase_and_rebases_unrepresentable_authored_interval() {
    let (b, id) = authored_wall(FRAC_PI_2);
    let p = cut("test-owner", at(1.));
    let mut forged = section(&b, &id, &p);
    forged.charts[0].owner.body = BodyId("wrong-wall-owner".into());
    assert!(matches!(
        split_cylinder_wall(&b, &id, &forged, 0, T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason })
            if reason.contains("owned by")
    ));
    let mut forged = section(&b, &id, &p);
    let SsiCurve::Conic { cosine, .. } = &mut forged.curve else {
        panic!("circle");
    };
    cosine.x = cosine.x.next_up();
    assert!(matches!(
        split_cylinder_wall(&b, &id, &forged, 0, T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason })
            if reason.contains("radius, and phase")
    ));
    let (noncardinal, id2) = authored_wall(0.25);
    assert!(matches!(
        split_cylinder_wall(&noncardinal, &id2, &section(&noncardinal, &id2, &p), 0, T),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason })
            if reason.contains("cardinal phase")
    ));

    let branch = section(&b, &id, &p);
    let mut inexact = b;
    let domain = inexact
        .coedges
        .iter_mut()
        .find_map(|c| {
            let PCurve2D::Line { start, end, domain } = &mut c.pcurve else {
                return None;
            };
            (start[0] == FRAC_PI_2 + TAU && start[0] == end[0]).then_some(domain)
        })
        .unwrap();
    domain.max = domain.max.next_up();
    super::super::super::validate::validate(&inexact, T).unwrap();
    // The one-ULP chart parameter change leaves the authored physical
    // seam intact. Its clipped chart parameter is not representable, but
    // the new exact anchors still define two genuine straight segments.
    let original = inexact.clone();
    let cut = split_cylinder_wall(&inexact, &id, &branch, 0, T).unwrap();
    assert_eq!(inexact, original);
    assert_eq!(cut.section.seam().point, Vec3::new(0., 5., 1.));
    assert!(matches!(
        &cut.section.seam().origin,
        VertexOrigin::OnRail { rail: RailKey::Section(key), parameter }
            if key == cut.section.key() && *parameter == FRAC_PI_2
    ));
    for (fragment, lo, hi) in [(&cut.below, 0., 1.), (&cut.above, 1., 4.)] {
        let high = fragment.slot(WallSlot::SeamHi);
        let low = fragment.slot(WallSlot::SeamLo);
        assert_eq!(high.master, Curve3D::Line {
            start: Vec3::new(0., 5., lo), end: Vec3::new(0., 5., hi),
        });
        assert_eq!(high.master, low.master);
        assert_eq!(high.interval, DirectedInterval { start: 0., end: 1. });
        assert_eq!(low.interval, DirectedInterval { start: 1., end: 0. });
        assert_eq!(high.start, low.end);
        assert_eq!(high.end, low.start);
    }
}
