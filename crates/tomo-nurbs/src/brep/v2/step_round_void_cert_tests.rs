use super::step_round_void_cert::round_void_profile;
use super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use super::*;
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};
fn slab(d: Vec3, holes: Vec<[f64; 2]>) -> BrepBodyV2 {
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
                .map(|center| {
                    vec![ProfileSegment::Arc {
                        center,
                        radius: 1.,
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
fn hole_count() {
    assert!(!round_void_profile(&slab(
        Vec3::new(0., 0., 3.),
        vec![[2., 2.], [5., 3.]]
    )))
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
