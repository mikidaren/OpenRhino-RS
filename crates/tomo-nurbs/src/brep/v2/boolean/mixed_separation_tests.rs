use super::*;
use crate::brep::v2::{
    boolean::ops::{boolean_op, BooleanOpV2},
    measure::{measure, volume_centroid},
    primitives::{create_cone, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::create_heightfield_solid,
    BodyId, RigidPlacement, TopologyRef,
};
use crate::{ControlPoint, NurbsSurface};
use std::collections::BTreeSet;

const TOL: f64 = 1e-9;

fn roof() -> BrepBodyV2 {
    // Independent quadratic Bernstein graph: z=3+3u(1-u)v(1-v)
    // over a 6 by 4 m rectangle, hence volume 24*(3+3/36)=74 m³.
    let poles = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        3. * f64::from(i),
                        2. * f64::from(j),
                        if (i, j) == (1, 1) { 3.75 } else { 3. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let knots = vec![0., 0., 0., 1., 1., 1.];
    let surface = NurbsSurface::new(2, 2, knots.clone(), knots, 3, 3, poles).unwrap();
    create_heightfield_solid(BodyId("host".into()), Plane::xy(), 6., 4., &surface, TOL).unwrap()
}

fn cutter(x: f64, cone: bool) -> BrepBodyV2 {
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, 2., 1.),
        ..Plane::xy()
    })
    .unwrap();
    let id = BodyId("analytic".into());
    if cone {
        create_cone(id, placement, 1., 2.).unwrap()
    } else {
        create_cylinder(id, placement, 1., 2.).unwrap()
    }
}

fn topology_count(b: &BrepBodyV2) -> usize {
    1 + b.shells.len()
        + b.faces.len()
        + b.loops.len()
        + b.coedges.len()
        + b.edges.len()
        + b.vertices.len()
}

#[test]
fn wave_e2_strict_mixed_separation_boolean_keeps_real_closed_supports_and_full_ancestry() {
    let a = roof();
    // Mixed nonplanar tensor shells don't have a scalar combined mass
    // report. Their dedicated polynomial moments integrate the actual roof.
    assert!((volume_centroid(&a, TOL).unwrap().volume - 74.).abs() < 1e-10);
    for cone in [false, true] {
        let b = cutter(8., cone);
        let volume = if cone {
            2. * std::f64::consts::PI / 3.
        } else {
            2. * std::f64::consts::PI
        };
        assert!((measure(&b).unwrap().volume - volume).abs() < 1e-10);
        assert_ne!(a.placement, b.placement);
        assert!(certify_mixed_separation(&a, &b, TOL).unwrap());
        assert!(certify_mixed_separation(&b, &a, TOL).unwrap());
        for (left, right) in [(&a, &b), (&b, &a)] {
            for (op, keep) in [
                (BooleanOpV2::Union, vec![left, right]),
                (BooleanOpV2::Intersection, vec![]),
                (BooleanOpV2::Difference, vec![left]),
            ] {
                let r = boolean_op(left, right, op, TOL).unwrap();
                assert_eq!(r.bodies.iter().collect::<Vec<_>>(), keep);
                let expected: usize = keep.iter().map(|b| topology_count(b)).sum();
                assert_eq!(r.evolution.preserved.len(), expected);
                assert_eq!(
                    r.evolution.deleted.len(),
                    topology_count(left) + topology_count(right) - expected
                );
                assert!(
                    r.evolution.created.is_empty()
                        && r.evolution.merged.is_empty()
                        && r.evolution.split.is_empty()
                );
                let ledger = r
                    .evolution
                    .preserved
                    .iter()
                    .map(|p| {
                        assert_eq!(p.from, p.to);
                        (p.from.body.clone(), p.from.entity.clone())
                    })
                    .chain(
                        r.evolution
                            .deleted
                            .iter()
                            .map(|p: &TopologyRef| (p.body.clone(), p.entity.clone())),
                    )
                    .collect::<BTreeSet<_>>();
                assert_eq!(ledger.len(), topology_count(left) + topology_count(right));
                for result in r.bodies {
                    assert!(validate::validate(&result, TOL).is_ok());
                    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                        let step = write_step(&result, schema).unwrap();
                        assert!(step.contains("CLOSED_SHELL(") && !step.contains("TRIANGULATED"));
                        let roundtrip = read_step(&step).unwrap();
                        assert_eq!(roundtrip, result);
                    }
                }
            }
        }
    }
}

#[test]
fn wave_e2_strict_mixed_separation_never_admits_touch_overlap_or_invalid_shell() {
    let a = roof();
    for cone in [false, true] {
        for x in [7., 7. - 1. / 4096., 6.] {
            let b = cutter(x, cone);
            assert!(!certify_mixed_separation(&a, &b, TOL).unwrap());
            for op in [
                BooleanOpV2::Union,
                BooleanOpV2::Intersection,
                BooleanOpV2::Difference,
            ] {
                assert!(matches!(
                    boolean_op(&a, &b, op, TOL),
                    Err(BrepV2Error::UnsupportedGeometry { .. })
                ));
            }
        }
        let mut damaged = cutter(8., cone);
        damaged.coedges[0].twin = None;
        assert!(certify_mixed_separation(&a, &damaged, TOL).is_err());
    }
}
