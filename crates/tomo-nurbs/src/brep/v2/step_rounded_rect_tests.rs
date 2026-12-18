use crate::brep::v2::{
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    *,
};
use std::f64::consts::{FRAC_PI_2 as Q, PI};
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

const AP: [StepSchema; 2] = [StepSchema::Ap214, StepSchema::Ap242];

fn physical(b: &BrepBodyV2, size: [f64; 3], void_size: [f64; 2], radius: f64, center: [f64; 2]) {
    validate::validate(b, 1e-8).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (24, 36, 14, 16, 72)
    );
    assert_eq!(b.shells.len(), 1);
    let mut exact_walls = 0;
    for f in &b.faces {
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc {
                radius: r, angles, ..
            },
            ..
        } = &f.surface
        {
            assert!((*r - radius).abs() < 1e-10);
            assert!((angles.max - angles.min - Q).abs() < 1e-14);
            exact_walls += 1;
        }
    }
    assert_eq!(exact_walls, 4);
    let mut counts = [0; 2];
    let inner = b.faces.iter().flat_map(|f| &f.inner_loops);
    assert_eq!(inner.clone().count(), 2);
    for id in inner {
        let l = b.loops.iter().find(|l| &l.id == id).unwrap();
        assert_eq!(l.coedges.len(), 8);
        for cid in &l.coedges {
            let c = b.coedges.iter().find(|c| &c.id == cid).unwrap();
            if let PCurve2D::Arc {
                radius: r,
                angles,
                reversed,
                ..
            } = c.pcurve
            {
                assert!((r - radius).abs() < 1e-10);
                assert!((angles.max - angles.min - Q).abs() < 1e-14);
                counts[usize::from(reversed)] += 1;
            }
        }
    }
    assert_eq!(
        counts,
        [4, 4],
        "one cap uses opposite directed quarter trims from the other"
    );
    let [w, d, h] = size;
    let [u, v] = void_size;
    let hole = u * v - (4. - PI) * radius * radius;
    let profile = w * d - hole;
    let perimeter = 2. * (w + d) + 2. * (u + v) - (8. - 2. * PI) * radius;
    let m = measure::measure(b).unwrap();
    assert!((m.volume - profile * h).abs() < 1e-9);
    assert!((m.area - (2. * profile + perimeter * h)).abs() < 1e-9);
    assert!((m.centroid.x - (w * d * 0.5 * w - hole * center[0]) / profile).abs() < 1e-10);
    assert!((m.centroid.y - (w * d * 0.5 * d - hole * center[1]) / profile).abs() < 1e-10);
    assert!((m.centroid.z - h * 0.5).abs() < 1e-10);
}

fn exact_archive_and_step(b: &BrepBodyV2) {
    let json = serde_json::to_string(b).unwrap();
    assert_eq!(
        serde_json::to_string(&migrate::decode_v2_json(&json).unwrap()).unwrap(),
        json
    );
    for schema in AP {
        let s = write_step(b, schema).expect("bounded normal single rounded rectangle must export");
        assert_eq!(s.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 4);
        assert_eq!(s.matches("=CLOSED_SHELL(").count(), 1);
        assert_eq!(s.matches("=SURFACE_CURVE(").count(), 16);
        assert_eq!(s.matches("=PCURVE(").count(), 24);
        assert!(!s.contains("SEAM_CURVE("));

        assert!(!s.contains("FACETED_BREP("));
        assert_eq!(
            &read_step(&s).unwrap(),
            b,
            "{schema:?} changed geometry, order, exact trims or IDs"
        );
    }
}

#[test]
fn rounded_rect_native_quarters_and_both_cap_senses_are_exact() {
    let b = slab();
    physical(&b, [8., 6., 0.25], [4., 3.5], 0.5, [4., 3.]);
    let edge = b.edges.iter().find(|e| e.id.0 == "1:5:base").unwrap();
    let Curve3D::Line { end, .. } = edge.curve else {
        panic!("expected straight bottom edge")
    };
    let vertex = b.vertices.iter().find(|v| v.id == edge.end).unwrap();
    assert_eq!(end.y, 1.75);
    assert_eq!(vertex.position.y, 1.7499999999999998);
    assert_ne!(end.y.to_bits(), vertex.position.y.to_bits());
    exact_archive_and_step(&b);

    for schema in AP {
        let text = write_step(&b, schema).unwrap();
        let edge_record = text
            .lines()
            .find(|l| l.contains("=EDGE_CURVE('1:5:base',"))
            .unwrap();
        let trim_id = edge_record.rsplit(',').nth(1).unwrap();
        let trim_prefix = format!("{trim_id}=TRIMMED_CURVE(");
        let trim = text.lines().find(|l| l.starts_with(&trim_prefix)).unwrap();
        let (trim_first, _) = trim.rsplit_once("),.T.,.CARTESIAN.);").unwrap();
        let (trim_open, _) = trim_first.rsplit_once('(').unwrap();
        assert_eq!(
            read_step(&text).unwrap(),
            b,
            "control STEP must parse before mutation"
        );
        assert!(!text.contains("#999999="));
        for y in ["1.748", "1.750000000002"] {
            let numerical_y: f64 = y.parse().unwrap();
            assert!((numerical_y - vertex.position.y).abs() > 1e-12);
            let new_point = format!("#999999=CARTESIAN_POINT('',(6.,{y},0.));");
            let wrong_trim = format!("{new_point}\n{trim_open}(#999999),.T.,.CARTESIAN.);");
            // Both displacements preserve the infinite line, but disagree
            // with the named vertex: 2 mm and just over 2 pm, respectively.
            assert!(
                mismatch(read_step(&text.replace(trim, &wrong_trim))),
                "{schema:?} accepted y={y}"
            );
        }
    }
}

fn mismatch(r: Result<BrepBodyV2, BrepV2Error>) -> bool {
    matches!(
        r,
        Err(BrepV2Error::UnsupportedInterchange(_)
            | BrepV2Error::InvalidTopology { .. }
            | BrepV2Error::InvalidGeometry { .. })
    )
}

#[test]
fn rounded_rect_raw_mm_both_ap_reject_wrong_quarter_and_wrong_mixed_rail_owner() {
    let raw = include_str!("fixtures/rounded-rect-opening-214.stp");
    let ap214 = "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));";
    assert_eq!(raw.matches(ap214).count(), 1);
    let ap242 = raw.replace(
        ap214,
        "FILE_SCHEMA(('AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF'));",
    );
    for source in [raw, &ap242] {
        let b = read_step(source).expect("independent metric mixed opening must import");
        physical(&b, [8.4, 6.1, 0.26], [4.4, 2.4], 0.35, [3.6, 2.45]);
        exact_archive_and_step(&b);
        // Keep the radius, model endpoints, physical edge, target plane and all
        // incidence; move only the parametric trim to the adjacent quarter.
        let from="#226=TRIMMED_CURVE('',#90,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(1.5707963267948966)),.T.,.PARAMETER.);";
        let to="#226=TRIMMED_CURVE('',#90,(PARAMETER_VALUE(1.5707963267948966)),(PARAMETER_VALUE(3.141592653589793)),.T.,.PARAMETER.);";
        assert_eq!(source.matches(from).count(), 1);
        assert!(mismatch(read_step(&source.replace(from, to))));
        // Wrong trim sense: values and endpoint pair are identical, but a
        // negative traversal chooses the complementary 270-degree locus.
        let reverse_sense = from.replace(".T.,.PARAMETER.", ".F.,.PARAMETER.");
        assert_ne!(reverse_sense, from);
        assert!(mismatch(read_step(&source.replace(from, &reverse_sense))));

        // Only the support of two straight/curved shared rails' PCURVEs
        // changes. The UV definitions and master 3D rail remain intact.
        let a = "#222=PCURVE('',#92,#221);";
        let c = "#286=PCURVE('',#108,#285);";
        assert_eq!(source.matches(a).count(), 1);
        assert_eq!(source.matches(c).count(), 1);
        let crossed = source
            .replace(a, "#222=PCURVE('',#108,#221);")
            .replace(c, "#286=PCURVE('',#92,#285);");
        assert!(mismatch(read_step(&crossed)));
    }
}
