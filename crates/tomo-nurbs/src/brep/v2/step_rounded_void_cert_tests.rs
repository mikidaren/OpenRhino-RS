use super::step_rounded_void_cert::rounded_void_profile;
use super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use super::*;
use std::f64::consts::{FRAC_PI_2 as Q, PI, TAU};
use tomo_geom::{Plane, Vec3};
fn seg(start: [f64; 2], end: [f64; 2]) -> ProfileSegment {
    ProfileSegment::Line { start, end }
}
fn arc(center: [f64; 2], a: f64) -> ProfileSegment {
    ProfileSegment::Arc {
        center,
        radius: 0.5,
        start_angle: a,
        sweep_angle: Q,
    }
}
fn slab() -> BrepBodyV2 {
    let p = [[0., 0.], [8., 0.], [8., 6.], [0., 6.]];
    create_extrude_profile(
        BodyId("Slab-One-Rounded-Rect-Opening".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4).map(|i| seg(p[i], p[(i + 1) % 4])).collect(),
            holes: vec![vec![
                seg([2.5, 1.25], [5.5, 1.25]),
                arc([5.5, 1.75], 3. * Q),
                seg([6., 1.75], [6., 4.25]),
                arc([5.5, 4.25], 0.),
                seg([5.5, 4.75], [2.5, 4.75]),
                arc([2.5, 4.25], Q),
                seg([2., 4.25], [2., 1.75]),
                arc([2.5, 1.75], PI),
            ]],
        },
        Vec3::new(0., 0., 0.25),
        1e-9,
    )
    .unwrap()
}

#[test]
fn reflected_rounded_void_preserves_topology_and_volume() {
    let b = slab();
    validate::validate(&b, 1e-9).unwrap();
    assert!(rounded_void_profile(&b));
    let m = measure::measure(&b).unwrap();
    assert!((m.volume - (8.75 - PI / 16.)).abs() < 1e-10);
}

fn opposite(o: Orientation) -> Orientation {
    if o == Orientation::Forward {
        Orientation::Reversed
    } else {
        Orientation::Forward
    }
}
fn swap_chart(frame: &mut Plane, angles: &mut ParameterRange) {
    frame.y_axis = frame.y_axis * (-1.);
    frame.normal = frame.normal * (-1.);
    *angles = ParameterRange {
        min: -angles.max,
        max: -angles.min,
    };
}
fn principal_round_slab() -> BrepBodyV2 {
    let mut b = slab();
    let mut curved_loops = Vec::new();
    for f in &mut b.faces {
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, angles, .. },
            ..
        } = &mut f.surface
        {
            swap_chart(frame, angles);
            f.domain.u = *angles;
            f.orientation = opposite(f.orientation);
            curved_loops.push(f.outer_loop.clone().unwrap());
        }
    }
    let mut arcs = Vec::new();
    for e in &mut b.edges {
        if let Curve3D::Arc { frame, angles, .. } = &mut e.curve {
            swap_chart(frame, angles);
            e.domain = *angles;
            std::mem::swap(&mut e.start, &mut e.end);
            arcs.push(e.id.clone());
        }
    }
    for c in &mut b.coedges {
        if arcs.contains(&c.edge) {
            c.orientation = opposite(c.orientation);
        }
        if b.loops
            .iter()
            .any(|l| curved_loops.contains(&l.id) && l.coedges.contains(&c.id))
        {
            if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
                start[0] = -start[0];
                end[0] = -end[0];
            }
        }
    }
    b
}

#[test]
fn principal_rounded_void_accepts_permuted_topology() {
    let mut b = principal_round_slab();
    b.faces.reverse();
    b.shells[0].faces.reverse();
    b.edges.reverse();
    b.coedges.reverse();
    b.loops.rotate_right(1);
    for l in &mut b.loops {
        l.coedges.rotate_right(1);
    }
    validate::validate(&b, 1e-9).unwrap();
    assert!(rounded_void_profile(&b));
}
#[test]
fn same_locus_shift_does_not_hide_chart_cut() {
    let mut b = slab();
    let f=b.faces.iter().find(|f|matches!(f.surface,Surface3D::ExtrudedSurface{profile:Curve3D::Arc{angles,..},..} if angles.min== -TAU)).unwrap();
    let l = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .unwrap();
    let c=b.coedges.iter_mut().find(|c| l.coedges.contains(&c.id)
        && matches!(c.pcurve, PCurve2D::Line{start,end,..} if start[0]== -TAU && end[0]== -TAU)).unwrap();
    if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
        start[0] = 0.;
        end[0] = 0.;
    }
    assert!(!rounded_void_profile(&b));
}
#[test]
fn unchanged_radius_does_not_admit_wrong_corner_support() {
    let mut b = slab();
    let mut arcs = b.faces.iter_mut().filter_map(|f| match &mut f.surface {
        Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, .. },
            ..
        } => Some(frame),
        _ => None,
    });
    let a = arcs.next().unwrap();
    let z = arcs.next().unwrap();
    std::mem::swap(&mut a.origin, &mut z.origin);
    assert!(!rounded_void_profile(&b));
}
#[test]
fn cap_with_a_displaced_straight_tangent_is_not_the_same_opening() {
    let mut b = slab();
    let loop_id = &b
        .faces
        .iter()
        .find(|f| !f.inner_loops.is_empty())
        .unwrap()
        .inner_loops[0];
    let l = b.loops.iter().find(|l| &l.id == loop_id).unwrap();
    let c = b
        .coedges
        .iter_mut()
        .find(|c| {
            l.coedges.contains(&c.id)
                && matches!(c.pcurve,PCurve2D::Line{start,end,..} if start[0]==end[0])
        })
        .unwrap();
    if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
        start[0] += 0.001;
        end[0] += 0.001;
    }
    assert!(!rounded_void_profile(&b));
}

#[test]
fn crossed_inner_rails_with_unchanged_edge_use_counts_fail_vertex_ownership() {
    let mut b = slab();
    let sample: Vec<_> = b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
        .take(2)
        .map(|f| {
            let l = b
                .loops
                .iter()
                .find(|l| Some(&l.id) == f.outer_loop.as_ref())
                .unwrap();
            b.coedges
                .iter()
                .position(|c| {
                    l.coedges.contains(&c.id)
                        && matches!(c.pcurve,PCurve2D::Line{start,end,..} if start[0]==end[0])
                })
                .unwrap()
        })
        .collect();
    let (i, j) = (sample[0], sample[1]);
    let a = b.coedges[i].edge.clone();
    let z = b.coedges[j].edge.clone();
    assert_ne!(a, z);
    b.coedges[i].edge = z;
    b.coedges[j].edge = a;
    assert!(!rounded_void_profile(&b));
}
