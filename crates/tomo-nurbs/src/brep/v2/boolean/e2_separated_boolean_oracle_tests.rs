//! Independent disjoint-case witness for the public Boolean path. The
//! two operands are genuine closed NURBS/analytic bodies. This test
//! does not certify an intersecting mixed-surface Boolean.
use super::ops::{boolean_op, BooleanOpV2, BooleanResultV2};
use crate::brep::v2::{
    measure::volume_centroid,
    primitives::{create_cone, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::create_heightfield_solid,
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, RigidPlacement, ShellKind, Surface3D, TopologyId, TopologyRef,
};
use crate::{ControlPoint, NurbsSurface};
use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::PathBuf;
use tomo_geom::{Plane, Vec3};

const TOL: f64 = 1e-9;

fn arch_roof() -> BrepBodyV2 {
    // H(u,v)=3+3u(1-u)v(1-v), x=6u, y=4v. Integrating the
    // monomials independently gives V=24*(3+3/36)=74.
    let knots = vec![0., 0., 0., 1., 1., 1.];
    let points = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        3. * f64::from(i),
                        2. * f64::from(j),
                        if i == 1 && j == 1 { 3.75 } else { 3. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let roof = NurbsSurface::new(2, 2, knots.clone(), knots, 3, 3, points).unwrap();
    create_heightfield_solid(
        BodyId("e2-arch-roof".into()),
        Plane::xy(),
        6.,
        4.,
        &roof,
        TOL,
    )
    .unwrap()
}

#[derive(Clone, Copy)]
enum Support {
    Cylinder,
    Cone,
}

impl Support {
    fn name(self) -> &'static str {
        match self {
            Self::Cylinder => "cylinder",
            Self::Cone => "cone",
        }
    }

    fn solid(self, base_x: f64) -> BrepBodyV2 {
        // Signed permutation around the support's own axis plus a distinct
        // world placement. The resulting body is not in the roof's frame.
        let placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(base_x, 2., 1.),
            x_axis: Vec3::unit_y(),
            y_axis: -Vec3::unit_x(),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let id = BodyId(format!("e2-{}", self.name()));
        match self {
            Self::Cylinder => create_cylinder(id, placement, 1., 2.).unwrap(),
            Self::Cone => create_cone(id, placement, 1., 2.).unwrap(),
        }
    }

    fn volume(self) -> f64 {
        match self {
            Self::Cylinder => 2. * PI,
            Self::Cone => 2. * PI / 3.,
        }
    }
}

type TopologyKey = (BodyId, TopologyId);

fn topology_key(r: &TopologyRef) -> TopologyKey {
    (r.body.clone(), r.entity.clone())
}

fn topology(body: &BrepBodyV2) -> BTreeSet<TopologyKey> {
    let qualify = |entity| (body.id.clone(), entity);
    let mut refs = BTreeSet::from([qualify(TopologyId::Body(body.id.clone()))]);
    macro_rules! extend {
        ($rows:ident, $kind:ident) => {
            refs.extend(
                body.$rows
                    .iter()
                    .map(|row| qualify(TopologyId::$kind(row.id.clone()))),
            );
        };
    }
    extend!(shells, Shell);
    extend!(faces, Face);
    extend!(loops, Loop);
    extend!(coedges, Coedge);
    extend!(edges, Edge);
    extend!(vertices, Vertex);
    refs
}

fn assert_identity_result(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    keep: &[&BrepBodyV2],
    result: &BooleanResultV2,
) {
    assert_eq!(result.bodies.len(), keep.len());
    for body in keep {
        assert_eq!(result.bodies.iter().find(|b| b.id == body.id), Some(*body));
    }
    let kept = keep
        .iter()
        .flat_map(|b| topology(b))
        .collect::<BTreeSet<_>>();
    let original = topology(left)
        .into_iter()
        .chain(topology(right))
        .collect::<BTreeSet<_>>();
    let changes = &result.evolution;
    assert!(changes.created.is_empty());
    assert!(changes.split.is_empty());
    assert!(changes.merged.is_empty());
    assert_eq!(changes.preserved.len(), kept.len());
    assert!(changes.preserved.iter().all(|r| r.from == r.to));
    assert_eq!(
        changes
            .preserved
            .iter()
            .map(|r| topology_key(&r.from))
            .collect::<BTreeSet<_>>(),
        kept
    );
    let deleted = original.difference(&kept).cloned().collect::<BTreeSet<_>>();
    assert_eq!(changes.deleted.len(), deleted.len());
    assert_eq!(
        changes
            .deleted
            .iter()
            .map(topology_key)
            .collect::<BTreeSet<_>>(),
        deleted
    );
}

fn step_witness(body: &BrepBodyV2, stem: &str, expected_volume: f64, surface: &str) {
    validate(body, TOL).unwrap();
    assert!(matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert!(body.coedges.iter().all(|c| c.twin.is_some()));
    let m = volume_centroid(body, TOL).unwrap();
    assert!((m.volume - expected_volume).abs() < 1e-10);
    let destination = std::env::var_os("TOMO_E2_SEPARATION_WITNESS_DIR").map(PathBuf::from);
    for (schema_name, schema) in [("ap214", StepSchema::Ap214), ("ap242", StepSchema::Ap242)] {
        let step = write_step(body, schema).unwrap();
        assert_eq!(step.matches("=MANIFOLD_SOLID_BREP(").count(), 1);
        assert!(step.contains(surface));
        assert!(!step.contains("FACETED_BREP") && !step.contains("TRIANGULATED_"));
        let cold = read_step(&step).unwrap();
        assert_eq!(cold, *body);
        assert!((volume_centroid(&cold, TOL).unwrap().volume - expected_volume).abs() < 1e-10);
        if let Some(dir) = &destination {
            std::fs::write(dir.join(format!("{stem}-{schema_name}.step")), step).unwrap();
        }
    }
}

#[test]
fn e2_separated_boolean_oracle_genuine_closed_operands_and_independent_step_witnesses() {
    let roof = arch_roof();
    assert_eq!(
        roof.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count(),
        1
    );
    let mut roof_witnessed = false;
    for support in [Support::Cylinder, Support::Cone] {
        let peer = support.solid(8.);
        let original = (roof.clone(), peer.clone());
        // Roof lies in x∈[0,6], the analytic body x∈[7,9]; genuinely
        // separated by one metre regardless of roof or Boolean code.
        let united = boolean_op(&roof, &peer, BooleanOpV2::Union, TOL).unwrap();
        assert_identity_result(&roof, &peer, &[&roof, &peer], &united);
        let united_reversed = boolean_op(&peer, &roof, BooleanOpV2::Union, TOL).unwrap();
        assert_identity_result(&peer, &roof, &[&roof, &peer], &united_reversed);
        for (left, right) in [(&roof, &peer), (&peer, &roof)] {
            let overlap = boolean_op(left, right, BooleanOpV2::Intersection, TOL).unwrap();
            assert_identity_result(left, right, &[], &overlap);
            let left_minus_right = boolean_op(left, right, BooleanOpV2::Difference, TOL).unwrap();
            assert_identity_result(left, right, &[left], &left_minus_right);
        }
        assert_eq!((&roof, &peer), (&original.0, &original.1));
        if !roof_witnessed {
            let b = united.bodies.iter().find(|b| b.id == roof.id).unwrap();
            step_witness(b, "roof", 74., "=B_SPLINE_SURFACE_WITH_KNOTS(");
            roof_witnessed = true;
        }
        let b = united.bodies.iter().find(|b| b.id == peer.id).unwrap();
        step_witness(
            b,
            support.name(),
            support.volume(),
            match support {
                Support::Cylinder => "=CYLINDRICAL_SURFACE(",
                Support::Cone => "=CONICAL_SURFACE(",
            },
        );
    }
}

#[test]
fn e2_separated_boolean_oracle_tangent_and_open_overlap_do_not_return_disjoint_identity() {
    let roof = arch_roof();
    for support in [Support::Cylinder, Support::Cone] {
        // x=7 touches the x=6 roof wall. At x=7−δ and y=2,
        // x=6−δ/4 penetrates both interiors: choose z=2 for the
        // cylinder and z=1+δ/4 for the narrowing cone.
        let delta = 1. / 4096.;
        for contact in [7., 7. - delta] {
            let peer = support.solid(contact);
            let original = (roof.clone(), peer.clone());
            for (left, right) in [(&roof, &peer), (&peer, &roof)] {
                for op in [
                    BooleanOpV2::Union,
                    BooleanOpV2::Intersection,
                    BooleanOpV2::Difference,
                ] {
                    assert!(
                        matches!(
                            boolean_op(left, right, op, TOL),
                            Err(BrepV2Error::UnsupportedGeometry { .. }
                                | BrepV2Error::UnsupportedDegeneracy { .. })
                        ),
                        "contact and overlap must be refused, not treated as disjoint"
                    );
                }
            }
            assert_eq!((&roof, &peer), (&original.0, &original.1));
        }
    }
}

#[test]
fn e2_coaxial_oracle_off_midpoint_weighted_root_and_reversed_chart() {
    use super::coaxial_meridian::{intersect_coaxial_meridian, CoaxialCrossing, CoaxialRadiusLaw};
    use crate::brep::v2::{Curve3D, PCurve2D, ParameterRange};
    use std::f64::consts::TAU;

    let source_domain = ParameterRange { min: 8., max: 12. };
    let axial_domain = ParameterRange { min: 0., max: 25. };
    let support = CoaxialRadiusLaw::Cylinder { radius: 3. };
    let frame = Plane {
        origin: Vec3::new(10., -3., 7.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    let controls = [
        ControlPoint::new(Vec3::new(2., 0., 1.), 1.),
        ControlPoint::new(Vec3::new(3.5, 0., 1.), 2.),
        ControlPoint::new(Vec3::new(6., 0., 23.), 1.),
    ];
    // In Bernstein form w_i (r_i - 3) = [-1,1,3], so the
    // signed numerator is 4t−1. At t=1/4, basis = [9,6,1]/16;
    // weight sum = 22/16, height numerator = 44/16. Reversal
    // changes source parameter and crossing, but not the exact circle.
    for reversed in [false, true] {
        let mut points = controls.clone();
        if reversed {
            points.reverse();
        }
        let curve =
            crate::NurbsCurve::new(2, vec![8., 8., 8., 12., 12., 12.], points.to_vec(), false)
                .unwrap();
        let result = intersect_coaxial_meridian(&curve, frame, support, axial_domain)
            .unwrap()
            .unwrap();
        let (t, u, crossing) = if reversed {
            (0.75, 11., CoaxialCrossing::OutsideToInside)
        } else {
            (0.25, 9., CoaxialCrossing::InsideToOutside)
        };
        assert_eq!(result.source_domain(), source_domain);
        assert_eq!(result.normalized_parameter(), t);
        assert_eq!(result.source_parameter(), u);
        assert_eq!(result.crossing(), crossing);
        assert_eq!(result.radius(), 3.);
        assert_eq!(result.axial_height(), 2.);
        assert_eq!(
            result.master(),
            &Curve3D::Circle {
                frame: Plane {
                    origin: Vec3::new(12., -3., 7.),
                    ..frame
                },
                radius: 3.
            }
        );
        assert_eq!(
            result.revolution_pcurve(),
            PCurve2D::Line {
                start: [u, 0.],
                end: [u, TAU],
                domain: ParameterRange { min: 0., max: TAU }
            }
        );
    }
}
