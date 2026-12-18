use super::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment as S},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D,
};
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};
fn line(start: [f64; 2], end: [f64; 2]) -> S {
    S::Line { start, end }
}

fn d_product() -> BrepBodyV2 {
    d_product_height(0.25)
}
fn d_product_height(height: f64) -> BrepBodyV2 {
    d_product_displaced(Vec3::new(0., 0., height))
}
fn d_product_displaced(displacement: Vec3) -> BrepBodyV2 {
    create_extrude_profile(
        BodyId("north D with circular and square services".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: vec![
                line([0., 4.], [8., 4.]),
                line([8., 4.], [8., 8.]),
                S::Arc {
                    center: [4., 8.],
                    radius: 4.,
                    start_angle: 0.,
                    sweep_angle: PI,
                },
                line([0., 8.], [0., 4.]),
            ],
            holes: vec![
                vec![S::Arc {
                    center: [2., 6.],
                    radius: 0.5,
                    start_angle: 0.,
                    sweep_angle: TAU,
                }],
                vec![
                    line([5., 5.], [6., 5.]),
                    line([6., 5.], [6., 6.]),
                    line([6., 6.], [5., 6.]),
                    line([5., 6.], [5., 5.]),
                ],
            ],
        },
        displacement,
        1e-8,
    )
    .unwrap()
}
fn arc_id(b: &BrepBodyV2, r: f64) -> &str {
    &b.edges
        .iter()
        .find(
            |e| matches!(e.curve,Curve3D::Arc{frame,radius,..} if radius==r && frame.origin.z==0.),
        )
        .unwrap()
        .id
        .0
}
fn pcurve_for<'a>(step: &'a str, e: &str, cap: &str) -> &'a str {
    let edge = step
        .lines()
        .find(|l| l.contains(&format!("=EDGE_CURVE('{e}',")))
        .unwrap();
    let w = edge.rsplit(',').nth(1).unwrap();
    let prefix = format!("{w}=SURFACE_CURVE(");
    let list = step
        .lines()
        .find(|l| l.starts_with(&prefix))
        .unwrap()
        .split_once(",(")
        .unwrap()
        .1
        .split_once("),")
        .unwrap()
        .0;
    list.split(',')
        .find_map(|id| {
            let prefix = format!("{id}=PCURVE('',{cap},");
            step.lines().find(|l| l.starts_with(&prefix))
        })
        .unwrap()
}
#[test]
fn step_d_product_true_arch_and_two_independent_voids() {
    let b = d_product();
    validate(&b, 1e-8).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (20, 30, 12, 16, 60)
    );
    assert_eq!(
        b.faces.iter().filter(|f| f.inner_loops.len() == 2).count(),
        2
    );
    let count = |r| {
        b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Arc{radius,angles,..} if radius==r && ((angles.max-angles.min)-PI).abs()<1e-12)).count()
    };
    assert_eq!((count(4.), count(0.5)), (2, 4));
    let m = measure(&b).unwrap();
    let a = 31. + 7.75 * PI;
    assert!((m.volume - a / 4.).abs() < 1e-10);
    assert!((m.area - (2. * a + (20. + 5. * PI) / 4.)).abs() < 1e-10);
    assert!((m.centroid.x - (122.5 + 31.5 * PI) / a).abs() < 1e-10);
    assert!((m.centroid.y - (192. - 5.5 + 128. / 3. + 62.5 * PI) / a).abs() < 1e-10);
    assert!((m.centroid.z - 0.125).abs() < 1e-10);
    let archive = serde_json::to_string(&b).unwrap();
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&archive).unwrap()).unwrap(),
        archive
    );
    assert!(
        super::step_d_void_cert::d_void_profile(&b),
        "mixed-cap ownership certificate"
    );
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, ap).expect("true analytic D product must roundtrip");
        assert_eq!(s.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 3);
        assert_eq!(s.matches("=SURFACE_CURVE(").count(), 10);
        assert_eq!(s.matches("=PCURVE(").count(), 18);
        assert!(!s.contains("FACETED_BREP("));
        let back = read_step(&s).unwrap();
        assert_eq!(back, b);
        assert_eq!(write_step(&back, ap).unwrap(), s);
        let cap = s
            .lines()
            .find(|l| l.contains("=ADVANCED_FACE('base',"))
            .unwrap()
            .rsplit(',')
            .nth(1)
            .unwrap();
        let aa = pcurve_for(&s, arc_id(&b, 4.), cap);
        let bb = pcurve_for(&s, arc_id(&b, 0.5), cap);
        let (a0, a1) = aa.rsplit_once(',').unwrap();
        let (b0, b1) = bb.rsplit_once(',').unwrap();
        assert_ne!(a1, b1);
        let wrong = s
            .lines()
            .map(|l| {
                if l == aa {
                    format!("{a0},{b1}")
                } else if l == bb {
                    format!("{b0},{a1}")
                } else {
                    l.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(matches!(
            read_step(&wrong),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::InvalidTopology { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}

#[test]
fn step_d_product_independent_mm_source_and_bad_owner() {
    let raw = include_str!("fixtures/d-slab-214.stp");
    let decl = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(raw.matches(decl).count(), 1);
    let other = raw.replace(
        decl,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    for input in [raw, &other] {
        let b = read_step(input).unwrap();
        assert_eq!(
            (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len()
            ),
            (20, 30, 12, 16, 60)
        );
        let m = measure(&b).unwrap();
        assert!((m.volume - (31. + 7.75 * PI) * 0.25).abs() < 1e-10);
        assert!((m.area - (67. + 16.75 * PI)).abs() < 1e-10);
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, ap).unwrap();
            let back = read_step(&s).unwrap();
            assert_eq!(back, b);
            assert_eq!(write_step(&back, ap).unwrap(), s);
        }
        let cap = input
            .lines()
            .find(|l| l.contains("=ADVANCED_FACE('independent-bottom',"))
            .unwrap()
            .rsplit(',')
            .nth(1)
            .unwrap();
        let aa = pcurve_for(input, "o:e0:2", cap);
        let bb = pcurve_for(input, "b:e0:0", cap);
        let (a0, a1) = aa.rsplit_once(',').unwrap();
        let (b0, b1) = bb.rsplit_once(',').unwrap();
        assert_ne!(a1, b1);
        let wrong = input
            .lines()
            .map(|l| {
                if l == aa {
                    format!("{a0},{b1}")
                } else if l == bb {
                    format!("{b0},{a1}")
                } else {
                    l.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(matches!(
            read_step(&wrong),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::InvalidTopology { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}

#[test]
fn step_d_product_rejects_long_off_locus_bounded_rail() {
    let tall = d_product_height(4096.);
    let rail = tall.edges.iter().find(|e| {
        matches!(e.curve,Curve3D::Line{start,end} if start == Vec3::new(8.,8.,0.) && end==Vec3::new(8.,8.,4096.))
    }).unwrap();
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&tall, ap).unwrap();
        let get = |id: &str| {
            s.lines()
                .find(|line| line.starts_with(&format!("{id}=")))
                .unwrap()
        };
        let e = s
            .lines()
            .find(|line| line.contains(&format!("=EDGE_CURVE('{}',", rail.id.0)))
            .unwrap();
        let sc = get(e.rsplit(',').nth(1).unwrap());
        let trim = get(sc.split(',').nth(1).unwrap());
        let line = get(trim.split(',').nth(1).unwrap());
        let vector = get(line.split(',').nth(2).unwrap().trim_end_matches(");"));
        let id = vector.split(',').nth(1).unwrap();
        // Only the 3D supporting line direction is tilted. Its angular
        // deviation is below 1e-12 but its far endpoint misses by >3 nm.
        let bad = s.replace(get(id), &format!("{id}=DIRECTION('',(8.E-13,0.,1.));"));
        assert_ne!(s, bad);
        assert!(
            matches!(read_step(&bad),Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("authored LINE"))
        );
    }
}

#[test]
fn step_d_product_oblique_vector_preserves_shape_and_shear() {
    let d = Vec3::new(0.1875, 0., 0.25);
    let b = d_product_displaced(d);
    validate(&b, 1e-8).unwrap();
    let m = measure(&b).unwrap();
    let normal = measure(&d_product()).unwrap();
    assert!((m.volume - normal.volume).abs() < 1e-10);
    assert!((m.area - 120.75119673829406).abs() < 1e-8);
    assert!(
        m.centroid
            .distance(normal.centroid + d * 0.5 - Vec3::unit_z() * 0.125)
            < 1e-10
    );
    assert!(m.bounds.max.distance(Vec3::new(8.1875, 12., 0.25)) < 1e-10);
    assert!(super::step_d_void_cert::d_void_profile(&b));
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, ap).unwrap();
        let restored = read_step(&s).unwrap();
        assert_eq!(b, restored);
        assert_eq!(s, write_step(&restored, ap).unwrap());
        assert!(s.contains("(0.6,0.,0.8)"));
    }
}

#[test]
fn step_d_product_oblique_raw_rejects_same_length_wrong_shear() {
    let raw = include_str!("fixtures/oblique-d-slab-214.stp");
    let decl = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(raw.matches(decl).count(), 1);
    let ap242 = raw.replace(
        decl,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    for input in [raw, &ap242] {
        let b = read_step(input).unwrap();
        assert_eq!(
            (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len()
            ),
            (20, 30, 12, 16, 60)
        );
        let m = measure(&b).unwrap();
        assert!((m.volume - 13.836835766330225).abs() < 1e-10);
        assert!((m.area - 120.75119673829406).abs() < 1e-8);
        assert!(
            m.centroid
                .distance(Vec3::new(4.09502912782934, 7.688105407586318, 0.125))
                < 1e-10
        );
        for ap in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, ap).unwrap();
            let back = read_step(&s).unwrap();
            assert_eq!(back, b);
            assert_eq!(s, write_step(&back, ap).unwrap());
        }
        let get = |id: &str| {
            input
                .lines()
                .find(|l| l.starts_with(&format!("{id}=")))
                .unwrap()
        };
        let arch = input
            .lines()
            .find(|l| l.contains("=SURFACE_OF_LINEAR_EXTRUSION("))
            .unwrap();
        let v = get(arch.rsplit(',').next().unwrap().trim_end_matches(");"));
        let dir = v.split(',').nth(1).unwrap();
        let authored = format!("{dir}=DIRECTION('',(0.6,0.,0.8));");
        assert_eq!(get(dir), authored);
        // Change the exterior sweep's referenced vector only, keeping its
        // magnitude and every authored cap and rail coordinate unchanged.
        let bad = input.replace(&authored, &format!("{dir}=DIRECTION('',(-0.6,0.,0.8));"));
        assert_ne!(bad, input);
        assert!(matches!(
            read_step(&bad),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::InvalidTopology { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}
