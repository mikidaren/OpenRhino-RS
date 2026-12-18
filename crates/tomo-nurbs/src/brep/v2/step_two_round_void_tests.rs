use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, Surface3D,
};
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};

const AP: [StepSchema; 2] = [StepSchema::Ap214, StepSchema::Ap242];

fn slab(w: f64, d: f64, h: f64, holes: [([f64; 2], f64); 2]) -> BrepBodyV2 {
    let p = [[0., 0.], [w, 0.], [w, d], [0., d]];
    let outer = (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect();
    let holes = holes
        .into_iter()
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
        BodyId("slab with two through-bores".into()),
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

fn physical_2_hole(b: &BrepBodyV2, size: [f64; 3], holes: [([f64; 2], f64); 2]) {
    let [w, d, h] = size;
    validate(b, 1e-8).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (16, 24, 10, 14, 48)
    );
    assert_eq!(b.shells.len(), 1);
    assert_eq!(
        b.faces.iter().filter(|f| f.inner_loops.len() == 2).count(),
        2
    );
    assert_eq!(
        b.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>(),
        4
    );
    for ([x, y], r) in holes {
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
    let area = holes.map(|(_, r)| PI * r * r);
    let profile = w * d - area[0] - area[1];
    let perimeter = 2. * (w + d) + TAU * (holes[0].1 + holes[1].1);
    let expected_axis = |i: usize, half: f64| {
        (w * d * half - area[0] * holes[0].0[i] - area[1] * holes[1].0[i]) / profile
    };
    assert!((m.volume - profile * h).abs() < 1e-9);
    assert!((m.area - (2. * profile + h * perimeter)).abs() < 1e-9);
    assert!((m.centroid.x - expected_axis(0, w * 0.5)).abs() < 1e-10);
    assert!((m.centroid.y - expected_axis(1, d * 0.5)).abs() < 1e-10);
    assert!((m.centroid.z - h * 0.5).abs() < 1e-10);
}

fn both_roundtrips(b: &BrepBodyV2) {
    let archive = serde_json::to_string(b).unwrap();
    assert_eq!(
        serde_json::to_string(&decode_v2_json(&archive).unwrap()).unwrap(),
        archive
    );
    for schema in AP {
        let text = write_step(b, schema)
            .expect("must export two actual closed circular bores, not a one-bore approximation");
        assert_eq!(text.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 4);
        assert_eq!(text.matches("=CLOSED_SHELL(").count(), 1);
        assert!(!text.contains("FACETED_BREP("));
        assert_eq!(
            &read_step(&text).unwrap(),
            b,
            "{schema:?} altered IDs/trims or geometry"
        );
    }
}

#[test]
fn two_round_void_unequal_bores_are_preserved() {
    let holes = [([2., 2.], 1.), ([6., 4.], 0.5)];
    let b = slab(8., 6., 3., holes);
    physical_2_hole(&b, [8., 6., 3.], holes);
    both_roundtrips(&b);
}

fn malformed(r: Result<BrepBodyV2, BrepV2Error>) -> bool {
    matches!(
        r,
        Err(BrepV2Error::UnsupportedInterchange(_)
            | BrepV2Error::InvalidTopology { .. }
            | BrepV2Error::InvalidGeometry { .. })
    )
}

#[test]
fn two_round_void_equal_radii_do_not_hide_swapped_wall_supports() {
    let holes = [([2., 2.], 0.75), ([6., 4.], 0.75)];
    let b = slab(8., 6., 3., holes);
    physical_2_hole(&b, [8., 6., 3.], holes);
    both_roundtrips(&b); // Prove malformed geometry is not the only case refused.

    let mut swapped = b.clone();
    // Move one analytic wall chart to the other bore's center without any
    // changes to vertices, coedges, cap loops, edges, radius or chart bounds.
    let mut changed = 0;
    for face in &mut swapped.faces {
        if let Surface3D::ExtrudedSurface { profile, .. } = &mut face.surface {
            if let Curve3D::Arc { frame, radius, .. } = profile {
                if frame.origin.x == 2. && frame.origin.y == 2. {
                    assert_eq!(*radius, 0.75);
                    frame.origin.x = 6.;
                    frame.origin.y = 4.;
                    changed += 1;
                    break;
                }
            }
        }
    }
    assert_eq!(changed, 1);
    for schema in AP {
        assert!(matches!(
            write_step(&swapped, schema),
            Err(BrepV2Error::UnsupportedInterchange(_)
                | BrepV2Error::InvalidTopology { .. }
                | BrepV2Error::InvalidGeometry { .. })
        ));
    }
}

fn both_raw_schemas(source: &str, f: impl Fn(&str)) {
    let ap214 = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    let ap242 = "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));";
    assert_eq!(source.matches(ap214).count(), 1);
    let alt = source.replace(ap214, ap242);
    for raw in [source, &alt] {
        f(raw);
    }
}

#[test]
fn two_round_void_raw_metric_unequal_from_independent_writer() {
    let source = include_str!("fixtures/two-bores-unequal-214.stp");
    both_raw_schemas(source, |raw| {
        let body = read_step(raw).expect("independent two-hole metric corpus must import");
        physical_2_hole(
            &body,
            [8.4, 6.1, 0.26],
            [([2.375, 1.975], 0.575), ([6.25, 4.2], 0.825)],
        );
        both_roundtrips(&body);
    });
}

#[test]
fn two_round_void_raw_equal_radii_missing_specific_pcurve_owners() {
    let source = include_str!("fixtures/two-bores-equal-214.stp");
    both_raw_schemas(source, |raw| {
        let body = read_step(raw).expect("both correctly owned equal-radius holes must import");
        physical_2_hole(
            &body,
            [8.4, 6.1, 0.26],
            [([2.375, 1.975], 0.575), ([6.25, 4.2], 0.575)],
        );
        both_roundtrips(&body);
        // associated_geometry is a SET; reverse its textual order on all
        // model-curve wrappers without altering the model or entity IDs.
        let mut flipped = 0;
        let reverse = raw
            .lines()
            .map(|line| {
                if line.contains("=SURFACE_CURVE(") {
                    let (head, data) = line.split_once(",(").unwrap();
                    let (pair, tail) = data.split_once("),").unwrap();
                    let (a, b) = pair.split_once(',').unwrap();
                    flipped += 1;
                    format!("{head},({b},{a}),{tail}")
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(flipped, 12);
        assert_eq!(read_step(&reverse).unwrap(), body);
        // This exchange swaps only the two PCURVE support references. Geometry
        // sizes, faces, incidence, coordinates, angular limits, chart paths,
        // and number of associated PCURVEs per support are all unchanged.
        let left = "#190=PCURVE('',#120,#189);";
        let right = "#304=PCURVE('',#234,#303);";
        assert_eq!(raw.matches(left).count(), 1);
        assert_eq!(raw.matches(right).count(), 1);
        let cross = raw
            .replace(left, "#190=PCURVE('',#234,#189);")
            .replace(right, "#304=PCURVE('',#120,#303);");
        assert!(malformed(read_step(&cross)));
        // Independent wrapper-level negative: leave PCURVE definitions
        // intact, but cross-wire one rail association from each bore.
        let a = "#199=SURFACE_CURVE('',#182,(#190,#198),.CURVE_3D.);";
        let b = "#313=SURFACE_CURVE('',#296,(#304,#312),.CURVE_3D.);";
        assert_eq!(raw.matches(a).count(), 1);
        assert_eq!(raw.matches(b).count(), 1);
        let wrong_rail = raw
            .replace(a, "#199=SURFACE_CURVE('',#182,(#304,#198),.CURVE_3D.);")
            .replace(b, "#313=SURFACE_CURVE('',#296,(#190,#312),.CURVE_3D.);");
        assert!(malformed(read_step(&wrong_rail)));
    });
}
