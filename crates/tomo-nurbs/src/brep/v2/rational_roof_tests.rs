use super::{
    migrate::decode_v2_json,
    roof_graph::bounded_rational_roof,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::create_heightfield_solid,
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, PCurve2D, ShellKind, Surface3D,
};
use crate::{ControlPoint, NurbsSurface};
use tomo_geom::{Plane, Vec3};

const AP: [StepSchema; 2] = [StepSchema::Ap214, StepSchema::Ap242];
const K: [f64; 6] = [0., 0., 0., 1., 1., 1.];
fn net(w: f64) -> NurbsSurface {
    NurbsSurface::new(
        2,
        2,
        K.to_vec(),
        K.to_vec(),
        3,
        3,
        (0..9)
            .map(|i| {
                ControlPoint::new(
                    Vec3::new(
                        3. * (i / 3) as f64,
                        2. * (i % 3) as f64,
                        if i == 4 { 3.75 } else { 3. },
                    ),
                    if i == 4 { w } else { 1. },
                )
            })
            .collect(),
    )
    .unwrap()
}

fn witness(b: &BrepBodyV2, w: f64) {
    validate(b, 1e-8).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (8, 12, 6, 6, 24)
    );
    assert_eq!(b.shells.len(), 1);
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!(b.vertices.iter().filter(|v| v.position.z == 0.).count(), 4);
    assert_eq!(b.vertices.iter().filter(|v| v.position.z == 3.).count(), 4);
    let roofs = b
        .faces
        .iter()
        .filter_map(|f| match &f.surface {
            Surface3D::NurbsSurface { surface } => Some((f, surface)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(cap, s)] = roofs.as_slice() else {
        panic!("expected exactly one authored roof")
    };
    assert_eq!(*s, &net(w));
    let lp = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == cap.outer_loop.as_ref())
        .unwrap();
    assert_eq!(lp.coedges.len(), 4);
    assert!(cap.inner_loops.is_empty());
    let mut sides = [false; 4];
    for id in &lp.coedges {
        let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            panic!("roof trim is not affine")
        };
        assert_eq!((domain.min, domain.max), (0., 1.));
        for q in [start, end] {
            assert!(q.into_iter().all(|x| x == 0. || x == 1.));
        }
        let side = if start[0] == end[0] && start[1] != end[1] {
            usize::from(start[0] == 1.)
        } else if start[1] == end[1] && start[0] != end[0] {
            2 + usize::from(start[1] == 1.)
        } else {
            panic!("not a full natural side")
        };
        assert!(!sides[side]);
        sides[side] = true;
    }
    assert_eq!(sides, [true; 4]);
    for (u, v) in [(0.5, 0.5), (0.25, 0.7), (0.6, 0.3)] {
        let g = 4. * u * (1. - u) * v * (1. - v);
        let d = 1. + (w - 1.) * g;
        let expected = Vec3::new(
            6. * (0.5 + (u - 0.5) / d),
            4. * (0.5 + (v - 0.5) / d),
            3. + 0.75 * w * g / d,
        );
        assert!(s.evaluate(u, v).distance(expected) < 1e-12);
    }
}

fn own_roundtrip(b: &BrepBodyV2, w: f64) {
    let json = serde_json::to_string(b).unwrap();
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&json).unwrap()).unwrap(),
        json
    );
    for ap in AP {
        let step = write_step(b, ap).unwrap();
        assert!(!step.contains("FACETED_BREP(") && !step.contains("TRIANGULATED_"));
        if w != 1. {
            assert_eq!(step.matches("RATIONAL_B_SPLINE_SURFACE(").count(), 1);
        }
        assert_eq!(&read_step(&step).unwrap(), b);
    }
}

#[test]
fn rational_roof_bounded_native_and_polynomial_control() {
    let make = |w| {
        create_heightfield_solid(
            BodyId("6x4 weighted roof".into()),
            Plane::xy(),
            6.,
            4.,
            &net(w),
            1e-9,
        )
    };
    for w in [0.5, 1., 1.5] {
        let b = make(w).unwrap();
        witness(&b, w);
        own_roundtrip(&b, w);
    }
    for w in [0.5_f64.next_down(), 1.5_f64.next_up()] {
        assert!(matches!(
            make(w),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
    }
}

#[test]
fn rational_roof_raw_boundary_weight_is_outside_profile() {
    let raw = include_str!("fixtures/unequal-rational-roof-214.stp");
    let ap214 = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(raw.matches(ap214).count(), 1);
    let ap242 = raw.replace(
        ap214,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    for input in [raw, &ap242] {
        let b = read_step(input).unwrap();
        witness(&b, 1.5);
        own_roundtrip(&b, 1.5);
        let w = "RATIONAL_B_SPLINE_SURFACE(((1.,1.,1.),(1.,1.5,1.),(1.,1.,1.)))";
        assert_eq!(input.matches(w).count(), 1);
        let edge_param = input.replace(
            w,
            "RATIONAL_B_SPLINE_SURFACE(((1.,2.,1.),(1.,1.5,1.),(1.,1.,1.)))",
        );
        assert!(matches!(
            read_step(&edge_param),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::UnsupportedGeometry { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}

#[test]
fn rational_roof_cert_refuses_shifted_grid_and_unproven_boundary_parameter() {
    let mut roof = net(1.125);
    assert_eq!(
        bounded_rational_roof(&roof, 6., 4., 1e-9),
        Some((3., 3.75, 1.125))
    );
    roof.control_points[1].weight = 2.;
    assert!((roof.evaluate(0., 0.25).y - 1.).abs() > 1e-3);
    assert!(bounded_rational_roof(&roof, 6., 4., 1e-9).is_none());
    let mut roof = net(1.125);
    roof.control_points[4].pos.x = 3_f64.next_up();
    assert!(bounded_rational_roof(&roof, 6., 4., 1e-9).is_none());
    roof.control_points[4].pos.x = 3.;
    roof.control_points[4].pos.z = 1e-9;
    assert!(bounded_rational_roof(&roof, 6., 4., 1e-9).is_none());
}

#[test]
fn rational_roof_moments_measure_weight_limits_without_claiming_area() {
    use super::measure::{measure, volume_centroid};
    for (w, volume, z) in [
        (0.5, 73.18872926471848, 1.5249327429701492),
        (1.5, 74.58396315308225, 1.5546854147026855),
    ] {
        let b = create_heightfield_solid(
            BodyId("measured weighted roof".into()),
            Plane::xy(),
            6.,
            4.,
            &net(w),
            1e-9,
        )
        .unwrap();
        let m = volume_centroid(&b, 1e-8).unwrap();
        assert!((m.volume - volume).abs() <= 2e-12);
        assert_eq!(m.centroid.x, 3.);
        assert_eq!(m.centroid.y, 2.);
        assert!((m.centroid.z - z).abs() <= 2e-13);
        assert!(
            matches!(
                measure(&b),
                Err(BrepV2Error::UnsupportedGeometry {
                    operation: "measure",
                    ..
                })
            ),
            "no certified rational surface area"
        );
        let mut outside = b.clone();
        let roof = outside
            .faces
            .iter_mut()
            .find_map(|f| match &mut f.surface {
                Surface3D::NurbsSurface { surface } => Some(surface),
                _ => None,
            })
            .unwrap();
        roof.control_points[4].weight = if w < 1. {
            0.5_f64.next_down()
        } else {
            1.5_f64.next_up()
        };
        assert!(matches!(
            volume_centroid(&outside, 1e-8),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "validate",
                ..
            })
        ));
    }
}

#[test]
fn rational_roof_moments_respect_negative_bump_and_rigid_placement() {
    use super::measure::volume_centroid;
    let mut s = net(1.5);
    let frame = Plane {
        origin: Vec3::new(100., 200., 10.),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    };
    let local = volume_centroid(
        &create_heightfield_solid(
            BodyId("roof dip".into()),
            Plane::xy(),
            6.,
            4.,
            &{
                s.control_points[4].pos.z = 2.25;
                s.clone()
            },
            1e-9,
        )
        .unwrap(),
        1e-8,
    )
    .unwrap();
    let world = volume_centroid(
        &create_heightfield_solid(BodyId("roof dip".into()), frame, 6., 4., &s, 1e-9).unwrap(),
        1e-8,
    )
    .unwrap();
    assert!((local.volume - (144. - 74.58396315308225)).abs() < 2e-12);
    assert_eq!(world.volume, local.volume);
    assert_eq!(world.centroid.x, 98.);
    assert_eq!(world.centroid.y, 203.);
    assert!((world.centroid.z - (10. + local.centroid.z)).abs() < 2e-13);
    s.control_points[4].pos.z = 3.;
    let flat = create_heightfield_solid(
        BodyId("flat rational roof".into()),
        Plane::xy(),
        6.,
        4.,
        &s,
        1e-9,
    )
    .unwrap();
    let m = volume_centroid(&flat, 1e-8).unwrap();
    assert!((m.volume - 72.).abs() < 2e-12);
    assert!((m.centroid.z - 1.5).abs() < 2e-13);
}

#[test]
fn rational_roof_area_encloses_both_weight_limits() {
    use super::measure::spline_area_bounds;
    for (w, reference) in [(0.5, 108.03808235687812), (1.5, 108.18104031232107)] {
        let b = create_heightfield_solid(
            BodyId("weighted area roof".into()),
            Plane::xy(),
            6.,
            4.,
            &net(w),
            1e-9,
        )
        .unwrap();
        let coarse = spline_area_bounds(&b, 1e-8, 0.12).unwrap();
        let tight = spline_area_bounds(&b, 1e-8, 0.025).unwrap();
        assert!(
            coarse.upper - coarse.lower <= 0.12
                && coarse.lower <= reference
                && coarse.upper >= reference
        );
        assert!(
            tight.upper - tight.lower <= 0.025
                && tight.lower <= reference
                && tight.upper >= reference
        );
        assert!(tight.upper - tight.lower <= coarse.upper - coarse.lower);
        assert!(matches!(
            spline_area_bounds(&b, 1e-8, 1e-16),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "spline_area",
                ..
            })
        ));
    }
}

#[test]
fn rational_roof_area_bounds_respect_rigid_placement() {
    use super::measure::{spline_area_bounds, spline_bounds};
    let frame = Plane {
        origin: Vec3::new(2., 3., 4.),
        ..Plane::xz()
    };
    let b = create_heightfield_solid(
        BodyId("translated weighted roof".into()),
        frame,
        6.,
        4.,
        &net(1.5),
        1e-9,
    )
    .unwrap();
    let bounds = spline_bounds(&b, 1e-8, 1e-6).unwrap();
    for (i, lo, hi) in [(0, 2., 8.), (1, -0.25, 3.), (2, 4., 8.)] {
        assert!(bounds.min_lo[i] <= lo && lo <= bounds.min_hi[i]);
        assert!(bounds.max_lo[i] <= hi && hi <= bounds.max_hi[i]);
        assert!(bounds.min_hi[i] - bounds.min_lo[i] <= 1e-6);
        assert!(bounds.max_hi[i] - bounds.max_lo[i] <= 1e-6);
    }
    let a = spline_area_bounds(&b, 1e-8, 0.12).unwrap();
    assert!(a.lower <= 108.18104031232107 && a.upper >= 108.18104031232107);
}
