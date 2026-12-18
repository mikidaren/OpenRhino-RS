use super::step_round_void_cert::{round_void_profile, MAX_ROUND_VOID_HOLES};
use super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use super::*;
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};
fn slab(d: Vec3, holes: Vec<[f64; 2]>) -> BrepBodyV2 {
    slab_radii(d, holes.into_iter().map(|p| (p, 1.)).collect())
}
fn slab_radii(d: Vec3, holes: Vec<([f64; 2], f64)>) -> BrepBodyV2 {
    let p = [[0., 0.], [8., 0.], [8., 6.], [0., 6.]];
    create_extrude_profile(
        BodyId("architect-slab".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
                .collect(),
            holes: holes
                .into_iter()
                .map(|(center, radius)| {
                    vec![ProfileSegment::Arc {
                        center,
                        radius,
                        start_angle: 0.,
                        sweep_angle: TAU,
                    }]
                })
                .collect(),
        },
        d,
        1e-9,
    )
    .unwrap()
}
fn model() -> BrepBodyV2 {
    slab(Vec3::new(0., 0., 3.), vec![[2., 2.]])
}
#[test]
fn positive_signed_hole() {
    let b = model();
    validate::validate(&b, 1e-9).unwrap();
    assert!(round_void_profile(&b))
}
#[test]
fn skew() {
    assert!(!round_void_profile(&slab(
        Vec3::new(0.5, 0., 3.),
        vec![[2., 2.]]
    )))
}
#[test]
fn shifted_uv_rail() {
    let mut b = model();
    let f = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
        .unwrap();
    let l = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .unwrap();
    let c = b
        .coedges
        .iter_mut()
        .find(|c| {
            l.coedges.contains(&c.id)
                && matches!(c.pcurve,PCurve2D::Line{start,end,..} if start[0]==end[0])
        })
        .unwrap();
    if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
        start[0] += TAU;
        end[0] += TAU
    };
    assert!(!round_void_profile(&b));
}
#[test]
fn split_ring_parameters() {
    let mut b = model();
    let f = b
        .faces
        .iter_mut()
        .find(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
        .unwrap();
    if let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { radius, .. },
        ..
    } = &mut f.surface
    {
        *radius += 0.1;
    }
    assert!(!round_void_profile(&b));
}
#[test]
fn wrong_semicircle_geometric_cert() {
    let mut b = model();
    let e = b
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::Arc { .. }))
        .unwrap();
    if let Curve3D::Arc { angles, .. } = &mut e.curve {
        angles.min += PI;
        angles.max += PI;
        e.domain = *angles
    }
    assert!(validate::validate(&b, 1e-9).is_err());
}
#[test]
fn far_world_is_not_far_local() {
    let mut b = model();
    let far = Vec3::new(2_f64.powi(54), 0., 0.);
    b.placement = RigidPlacement::try_from(Plane {
        origin: far,
        ..Plane::xz()
    })
    .unwrap();
    assert!(round_void_profile(&b));
    validate::validate(&b, 1e-9).unwrap();
    for e in &mut b.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => {
                *start = *start + far;
                *end = *end + far
            }
            Curve3D::Arc { frame, .. } => frame.origin = frame.origin + far,
            _ => panic!(),
        }
    }
    for v in &mut b.vertices {
        v.position = v.position + far;
    }
    for f in &mut b.faces {
        match &mut f.surface {
            Surface3D::Plane { frame }
            | Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { frame, .. },
                ..
            } => frame.origin = frame.origin + far,
            _ => panic!(),
        }
    }
    assert!(!round_void_profile(&b));
}
#[test]
fn front_basis_positive_halves() {
    let mut b = model();
    let mut loops = Vec::new();
    for f in &mut b.faces {
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, angles, .. },
            ..
        } = &mut f.surface
        {
            frame.y_axis = frame.y_axis * -1.;
            frame.normal = frame.normal * -1.;
            *angles = ParameterRange {
                min: -angles.max,
                max: -angles.min,
            };
            f.domain.u = *angles;
            f.orientation = if f.orientation == Orientation::Forward {
                Orientation::Reversed
            } else {
                Orientation::Forward
            };
            loops.push(f.outer_loop.clone().unwrap());
        }
    }
    for l in &b.loops {
        if loops.contains(&l.id) {
            for c in &mut b.coedges {
                if l.coedges.contains(&c.id) {
                    if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
                        start[0] = -start[0];
                        end[0] = -end[0];
                    }
                }
            }
        }
    }
    assert!(round_void_profile(&b));
    validate::validate(&b, 1e-9).unwrap();
}

fn two_bores(r2: f64) -> BrepBodyV2 {
    slab_radii(Vec3::new(0., 0., 3.), vec![([2., 2.], 1.), ([6., 4.], r2)])
}
#[test]
fn two_holes_same_or_different_radius_and_input_order() {
    for r2 in [1., 0.575] {
        let mut b = two_bores(r2);
        validate::validate(&b, 1e-9).unwrap();
        assert!(round_void_profile(&b));
        b.shells[0].faces.reverse();
        b.faces.reverse();
        b.loops.reverse();
        b.edges.reverse();
        b.coedges.reverse();
        for f in &mut b.faces {
            f.inner_loops.reverse();
        }
        for l in &mut b.loops {
            l.coedges.rotate_left(1);
        }
        validate::validate(&b, 1e-9).unwrap();
        assert!(round_void_profile(&b));
        let measured = measure::measure(&b).unwrap();
        assert!((measured.volume - 3. * (48. - PI * (1. + r2 * r2))).abs() < 1e-10);
    }
}
#[test]
fn two_holes_crossed_rails_do_not_form_a_partner_pair() {
    let mut b = two_bores(1.);
    let pick = |x| {
        b.faces.iter().find_map(|f| match f.surface {
        Surface3D::ExtrudedSurface {profile:Curve3D::Arc{frame,angles,..},..}
            if frame.origin.x==x && angles.min== -TAU => {
                b.loops.iter().find(|l| Some(&l.id)==f.outer_loop.as_ref())?
                    .coedges.iter().find_map(|id| {
                        let i=b.coedges.iter().position(|c| c.id==*id)?;
                        matches!(b.coedges[i].pcurve, PCurve2D::Line{start,end,..} if start[0]==end[0]).then_some(i)
                    })
            }
        _=>None,
    }).unwrap()
    };
    let (i, j) = (pick(2.), pick(6.));
    let first = b.coedges[i].edge.clone();
    b.coedges[i].edge = b.coedges[j].edge.clone();
    b.coedges[j].edge = first;
    assert!(!round_void_profile(&b));
}
#[test]
fn two_holes_crossed_cap_arcs_do_not_own_a_complete_loop() {
    let mut b = two_bores(1.);
    let f = b.faces.iter().find(|f| f.inner_loops.len() == 2).unwrap();
    let ix = |hole: &LoopId| {
        let l = b.loops.iter().find(|l| l.id == *hole).unwrap();
        b.coedges.iter().position(|c| c.id == l.coedges[0]).unwrap()
    };
    let (i, j) = (ix(&f.inner_loops[0]), ix(&f.inner_loops[1]));
    let first = b.coedges[i].edge.clone();
    b.coedges[i].edge = b.coedges[j].edge.clone();
    b.coedges[j].edge = first;
    assert!(!round_void_profile(&b));
}
#[test]
fn two_equal_radii_do_not_make_same_circle_frame() {
    let mut b = two_bores(1.);
    let f = b
        .faces
        .iter_mut()
        .find(|f| {
            matches!(f.surface,
        Surface3D::ExtrudedSurface { profile:Curve3D::Arc{frame,angles,..},..}
            if frame.origin.x==2. && angles.min== -TAU)
        })
        .unwrap();
    if let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { frame, .. },
        ..
    } = &mut f.surface
    {
        frame.origin = Vec3::new(6., 4., 0.);
    }
    assert!(!round_void_profile(&b));
}

fn perforated_slab(count: usize) -> BrepBodyV2 {
    let holes = (0..count)
        .map(|i| {
            (
                [0.8 + 1.5 * (i % 5) as f64, 0.75 + 1.5 * (i / 5) as f64],
                0.2 + 0.05 * (i % 3) as f64,
            )
        })
        .collect();
    slab_radii(Vec3::new(0., 0., 3.), holes)
}
#[test]
fn exact_three_to_sixteen_bores_even_with_reordered_components() {
    for n in [3, 8, MAX_ROUND_VOID_HOLES] {
        let mut b = perforated_slab(n);
        validate::validate(&b, 1e-9).unwrap();
        assert!(round_void_profile(&b));
        let r2 = (0..n)
            .map(|i| (0.2 + 0.05 * (i % 3) as f64).powi(2))
            .sum::<f64>();
        let measured = measure::measure(&b).unwrap();
        assert!((measured.volume - 3. * (48. - PI * r2)).abs() < 1e-10);
        // Same body with independent stable ID table and cap loop order.
        for f in &mut b.faces {
            f.inner_loops.reverse();
        }
        b.faces.rotate_left(3);
        b.loops.reverse();
        b.coedges.rotate_right(7);
        b.edges.reverse();
        b.vertices.rotate_left(2);
        assert!(round_void_profile(&b));
    }
}
#[test]
fn seventeen_native_bores_are_outside_only_the_step_profile() {
    let b = perforated_slab(MAX_ROUND_VOID_HOLES + 1);
    validate::validate(&b, 1e-9).unwrap();
    assert!(!round_void_profile(&b));
}
#[test]
fn last_of_sixteen_bores_has_to_own_its_equal_radius_support() {
    let mut b = perforated_slab(MAX_ROUND_VOID_HOLES);
    let f = b.faces.last_mut().unwrap();
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { frame, .. },
        ..
    } = &mut f.surface
    else {
        panic!("last face must be circular")
    };
    assert_eq!(frame.origin, Vec3::new(0.8, 5.25, 0.));
    frame.origin.y = 0.75; // first hole has the identical radius but entirely separate rails
    assert!(!round_void_profile(&b));
}
#[test]
fn otherwise_identical_bore_cannot_substitute_a_periodic_surface() {
    let mut b = perforated_slab(MAX_ROUND_VOID_HOLES);
    let f = b.faces.last_mut().unwrap();
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { frame, radius, .. },
        ..
    } = f.surface
    else {
        panic!("last face must be circular")
    };
    f.surface = Surface3D::Cylinder { frame, radius };
    assert!(!round_void_profile(&b));
}
