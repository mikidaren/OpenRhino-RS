use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D,
};
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};

const AP: [StepSchema; 2] = [StepSchema::Ap214, StepSchema::Ap242];

fn slab(w: f64, d: f64, h: f64, holes: &[([f64; 2], f64)]) -> BrepBodyV2 {
    let p = [[0., 0.], [w, 0.], [w, d], [0., d]];
    let outer = (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect();
    let holes = holes
        .iter()
        .copied()
        .map(|(center, radius)| {
            vec![ProfileSegment::Arc {
                center,
                radius,
                start_angle: 0.,
                sweep_angle: TAU,
            }]
        })
        .collect();
    create_extrude_profile(
        BodyId("slab with several through-bores".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes,
        },
        Vec3::new(0., 0., h),
        1e-8,
    )
    .unwrap()
}

fn physical_many_holes(b: &BrepBodyV2, size: [f64; 3], holes: &[([f64; 2], f64)]) {
    let [w, d, h] = size;
    validate(b, 1e-8).unwrap();
    let count = holes.len();
    let n = 4 + 2 * count;
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (2 * n, 3 * n, n + 2, n + 2 + 2 * count, 6 * n)
    );
    assert_eq!(b.shells.len(), 1);
    assert_eq!(
        b.faces
            .iter()
            .filter(|f| f.inner_loops.len() == count)
            .count(),
        2
    );
    assert_eq!(
        b.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>(),
        2 * count
    );
    for &([x, y], r) in holes {
        let mut caps = [0usize; 2];
        for edge in &b.edges {
            if let Curve3D::Arc {
                frame,
                radius,
                angles,
            } = &edge.curve
            {
                if (frame.origin.x - x).abs() < 1e-10 && (frame.origin.y - y).abs() < 1e-10 {
                    assert!((*radius - r).abs() < 1e-10);
                    assert!((angles.max - angles.min - PI).abs() < 1e-10);
                    let z = frame.origin.z;
                    if z.abs() < 1e-10 {
                        caps[0] += 1;
                    } else {
                        assert!((z - h).abs() < 1e-10);
                        caps[1] += 1;
                    }
                }
            }
        }
        assert_eq!(
            caps,
            [2, 2],
            "each bore needs two analytic halves on each distinct cap"
        );
    }
    let m = measure(b).unwrap();
    let areas = holes.iter().map(|(_, r)| PI * r * r).sum::<f64>();
    let profile = w * d - areas;
    let perimeter = 2. * (w + d) + TAU * holes.iter().map(|(_, r)| *r).sum::<f64>();
    let expected_axis = |i: usize, half: f64| {
        (w * d * half - holes.iter().map(|(p, r)| PI * r * r * p[i]).sum::<f64>()) / profile
    };
    assert!((m.volume - profile * h).abs() < 1e-9);
    assert!((m.area - (2. * profile + h * perimeter)).abs() < 1e-9);
    assert!((m.centroid.x - expected_axis(0, w * 0.5)).abs() < 1e-10);
    assert!((m.centroid.y - expected_axis(1, d * 0.5)).abs() < 1e-10);
    assert!((m.centroid.z - h * 0.5).abs() < 1e-10);
}

fn both_roundtrips(b: &BrepBodyV2, count: usize) {
    let archive = serde_json::to_string(b).unwrap();
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&archive).unwrap()).unwrap(),
        archive
    );
    for schema in AP {
        let text = write_step(b, schema).expect("must export all closed analytic bores");
        assert_eq!(
            text.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(),
            2 * count
        );
        assert_eq!(text.matches("=CLOSED_SHELL(").count(), 1);
        assert_eq!(text.matches("=SURFACE_CURVE(").count(), 6 * count);
        assert_eq!(text.matches("=PCURVE(").count(), 12 * count);
        assert!(!text.contains("SEAM_CURVE("));

        assert!(!text.contains("FACETED_BREP("));
        assert_eq!(
            &read_step(&text).unwrap(),
            b,
            "{schema:?} altered IDs/trims or geometry"
        );
    }
}

const EIGHT: [([f64; 2], f64); 8] = [
    ([2., 2.], 0.5),
    ([6., 2.], 0.5),
    ([11., 2.], 0.6),
    ([17., 2.], 0.75),
    ([2., 7.], 0.6),
    ([7., 7.], 0.75),
    ([12., 7.], 0.8),
    ([17., 7.], 0.95),
];

#[test]
fn many_round_void_eight_analytic_bores_survive_both_ap_schemas() {
    let b = slab(20., 10., 0.4, &EIGHT);
    physical_many_holes(&b, [20., 10., 0.4], &EIGHT);
    both_roundtrips(&b, 8);
}

fn boundary_holes(n: usize) -> Vec<([f64; 2], f64)> {
    (0..n)
        .map(|i| {
            (
                [2. + 4. * (i % 5) as f64, 2. + 4. * (i / 5) as f64],
                [0.5, 0.625, 0.75, 0.875][i % 4],
            )
        })
        .collect()
}

#[test]
fn many_round_void_sixteen_boundary_is_inclusive() {
    let holes = boundary_holes(16);
    let b = slab(24., 18., 0.5, &holes);
    physical_many_holes(&b, [24., 18., 0.5], &holes);
    both_roundtrips(&b, 16);
}

#[test]
fn many_round_void_seventeen_canonical_shape_is_native_valid_but_outside_step_scope() {
    let holes = boundary_holes(17);
    let b = slab(24., 18., 0.5, &holes);
    physical_many_holes(&b, [24., 18., 0.5], &holes);
    for schema in AP {
        assert!(matches!(
            write_step(&b, schema),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
}

#[test]
fn many_round_void_eight_independent_metric_ap_accepts_correct_bores_rejects_swapped_cap_owners() {
    let source = include_str!("fixtures/eight-bores-214.stp");
    let ap214 = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(source.matches(ap214).count(), 1);
    let other = source.replace(
        ap214,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    let holes = [
        ([2.5, 2.5], 0.375),
        ([7.5, 2.5], 0.575),
        ([12.5, 2.5], 0.725),
        ([17.5, 2.5], 0.475),
        ([2.5, 7.5], 0.575),
        ([7.5, 7.5], 0.875),
        ([12.5, 7.5], 0.375),
        ([17.5, 7.5], 0.675),
    ];
    for raw in [source, &other] {
        let b = read_step(raw).expect("independent, fully bounded 8-bore STEP must import");
        physical_many_holes(&b, [20., 10., 0.4], &holes);
        both_roundtrips(&b, 8);

        // Move neither circle, face, or cap support: exchange just the
        // definitions of two PCURVEs on the SAME bottom cap, same radius
        // and angular span. Each otherwise corresponds to a different hole.
        let a = "#288=PCURVE('',#90,#287);";
        let b = "#630=PCURVE('',#90,#629);";
        assert_eq!(raw.matches(a).count(), 1);
        assert_eq!(raw.matches(b).count(), 1);
        let wrong = raw
            .replace(a, "#288=PCURVE('',#90,#629);")
            .replace(b, "#630=PCURVE('',#90,#287);");
        assert!(matches!(
            read_step(&wrong),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::InvalidTopology { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}
