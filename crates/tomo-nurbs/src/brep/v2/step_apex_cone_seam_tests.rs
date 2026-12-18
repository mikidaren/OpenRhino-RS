// Register in step_io.rs with:
// #[cfg(test)]
// #[path = "step_apex_cone_seam_tests.rs"]
// mod apex_cone_seam_tests;
use super::*;
use crate::brep::v2::{measure::measure, validate::validate};
use std::f64::consts::{PI, TAU};

const RAW: [(StepSchema, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/apex-cone-r2-h2-214-mm.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/apex-cone-r2-h2-242-mm.stp"),
    ),
];

fn replace_once(raw: &str, old: &str, new: &str) -> String {
    assert_eq!(raw.matches(old).count(), 1, "{old}");
    raw.replacen(old, new, 1)
}

#[test]
fn apex_cone_seam_reads_independent_axial_mm_shell_in_both_schemas() {
    for (schema, raw) in RAW {
        let body = read_step(raw).unwrap();
        validate(&body, 1e-9).unwrap();
        assert_eq!(
            (
                body.shells.len(),
                body.faces.len(),
                body.loops.len(),
                body.vertices.len(),
                body.edges.len(),
                body.coedges.len()
            ),
            (1, 2, 2, 2, 2, 4),
            "{schema:?}"
        );
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        let cone = body
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Cone { .. }))
            .unwrap();
        assert_eq!((cone.domain.u.min, cone.domain.u.max), (0., TAU));
        assert_eq!((cone.domain.v.min, cone.domain.v.max), (0., 0.002));
        let generator = body
            .edges
            .iter()
            .find(|e| matches!(e.curve, Curve3D::Line { .. }))
            .unwrap();
        let Curve3D::Line { start, end } = generator.curve else {
            unreachable!()
        };
        assert_eq!(
            (start, end),
            (Vec3::new(0., 0., 0.002), Vec3::new(0.002, 0., 0.))
        );
        let uses = body
            .coedges
            .iter()
            .filter(|c| c.edge == generator.id)
            .collect::<Vec<_>>();
        let down = uses
            .iter()
            .find(|c| c.orientation == Orientation::Forward)
            .unwrap();
        let up = uses
            .iter()
            .find(|c| c.orientation == Orientation::Reversed)
            .unwrap();
        assert_eq!(uses.len(), 2);
        assert_eq!(down.twin.as_ref(), Some(&up.id));
        assert_eq!(up.twin.as_ref(), Some(&down.id));
        assert!(matches!(&down.pcurve, PCurve2D::Line { start, end, .. }
            if *start == [TAU, 0.] && *end == [TAU, 0.002]));
        assert!(matches!(&up.pcurve, PCurve2D::Line { start, end, .. }
            if *start == [0., 0.002] && *end == [0., 0.]));
        let m = measure(&body).unwrap();
        // Independent r=h=2 mm: V=8*pi/3 mm³, A=(4+4*sqrt(2))*pi mm².
        assert!((m.volume - (8. / 3.) * PI * 1e-9).abs() < 1e-17);
        assert!((m.area - (4. + 4. * 2f64.sqrt()) * PI * 1e-6).abs() < 1e-14);
        assert!(m.centroid.distance(Vec3::new(0., 0., 0.0005)) < 1e-12);
    }
}

fn with_line_anchor(raw: &str, p: &str) -> String {
    assert!(!raw.contains("#69="));
    replace_once(
        raw,
        "#20=LINE('',#7,#19);",
        &format!("#69=CARTESIAN_POINT('',({p}));\n#20=LINE('',#69,#19);"),
    )
}

#[test]
fn apex_cone_seam_rejects_branch_alias_independent_of_physical_lift() {
    for (schema, raw) in RAW {
        read_step(raw).unwrap();
        // #23 is the first chart's 2D anchor; #28 is already U=0.
        let bad = replace_once(
            raw,
            "#23=CARTESIAN_POINT('',(6.283185307179586,0.));",
            "#23=CARTESIAN_POINT('',(0.,0.));",
        );
        parse(&bad).unwrap();
        assert_eq!(
            bad.matches(
                "#33=SEAM_CURVE('one generator with two conical charts',#20,(#27,#32),.CURVE_3D.);"
            )
            .count(),
            1
        );
        let result = read_step(&bad);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
            if reason == "explicit chart curve disagrees with directed model edge or seam orbit"),
            "{schema:?}: duplicate U branch: {result:?}"
        );

        let duplicate = replace_once(
            raw,
            "#28=CARTESIAN_POINT('',(0.,0.));",
            "#28=CARTESIAN_POINT('',(6.283185307179586,0.));",
        );
        parse(&duplicate).unwrap();
        let result = read_step(&duplicate);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
            if reason == "ambiguous analytic pcurve orbit"),
            "{schema:?}: two charts claim the first directed branch: {result:?}"
        );
    }
}

#[test]
fn apex_cone_seam_rejects_source_line_off_rail_by_more_than_one_nm() {
    for (schema, raw) in RAW {
        let b = read_step(raw).unwrap();
        // The re-anchored infinite LINE has exactly the same support. (Use
        // raw mm so subtract-before-scaling can certify both endpoints.)
        let far = with_line_anchor(raw, "2000000000.,0.,-1999999998.");
        assert_eq!(read_step(&far).unwrap(), b, "{schema:?}: same support");
        let bad = with_line_anchor(raw, "2000000000.,0.0000015,-1999999998.");
        // The sole lateral offset is exactly 0.0000015mm (1.5nm):
        // direction (1,0,-1) and original endpoints lie in the XZ plane.
        parse(&bad).unwrap();
        let result = read_step(&bad);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
            if reason == "cannot certify both rail vertices on the STEP line within 1 nm"),
            "{schema:?}: real 1.5nm rail miss: {result:?}"
        );
    }
}

#[test]
fn apex_cone_seam_rejects_unequal_lateral_rim_chart_origin() {
    for (schema, raw) in RAW {
        read_step(raw).unwrap();
        // #36 is only the lateral U-line for the rim (not the actual CIRCLE
        // or the bottom-disk PCURVE). It should lie at the terminal axial V.
        // Exercise both a real 2nm axial discrepancy and incorrect slant V.
        for v in ["2.000002", "2.8284271247461903"] {
            let bad = replace_once(
                raw,
                "#36=CARTESIAN_POINT('',(0.,2.));",
                &format!("#36=CARTESIAN_POINT('',(0.,{v}));"),
            );
            parse(&bad).unwrap();
            assert_eq!(
                bad.matches("#46=SURFACE_CURVE('circular base rim',#35,(#40,#45),.CURVE_3D.);")
                    .count(),
                1
            );
            let result = read_step(&bad);
            assert!(
                matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason == "explicit chart curve disagrees with directed model edge or seam orbit"),
                "{schema:?}: terminal chart V={v} disagrees with real disk rim: {result:?}"
            );
        }
    }
}

#[test]
fn apex_cone_seam_writer_preserves_both_actual_face_chart_owners() {
    use crate::brep::v2::{primitives::create_cone, tessellate::tessellate};
    let native = create_cone(
        BodyId("exact native 2 mm cone".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.002,
        0.002,
    )
    .unwrap();
    for (_, raw) in RAW {
        let source = read_step(raw).unwrap();
        for b in [&native, &source] {
            for output in [StepSchema::Ap214, StepSchema::Ap242] {
                let written = write_step(b, output).unwrap();
                assert_eq!(written.matches("=SEAM_CURVE(").count(), 1);
                assert_eq!(written.matches("=SURFACE_CURVE(").count(), 1);
                assert_eq!(written.matches("=PCURVE(").count(), 4);
                assert!(!written.contains("TRIANGULATED") && !written.contains("FACETED_BREP"));
                let reopened = read_step(&written).unwrap();
                assert_eq!(&reopened, b);
                let shown = tessellate(&reopened, 1e-5).unwrap();
                for f in &b.faces {
                    assert!(shown.triangle_face_ids.contains(&f.id));
                }
                for e in &b.edges {
                    assert!(shown.edge_segment_ids.contains(&e.id));
                }
            }
        }
    }
}

#[test]
fn apex_cone_seam_unbounded_uv_speed_does_not_change_locus_or_ownership() {
    for (_, raw) in RAW {
        let b = read_step(raw).unwrap();
        let anchor = "#24=VECTOR('',#22,1.);";
        let changed = replace_once(raw, anchor, "#24=VECTOR('',#22,2.);");
        assert_eq!(read_step(&changed).unwrap(), b);
        let other = "#29=VECTOR('',#22,1.);";
        let changed = replace_once(&changed, other, "#29=VECTOR('',#22,3.);");
        assert_eq!(read_step(&changed).unwrap(), b);
        let bad = replace_once(
            &changed,
            "#28=CARTESIAN_POINT('',(0.,0.));",
            "#28=CARTESIAN_POINT('',(6.283185307179586,0.));",
        );
        assert!(
            matches!(read_step(&bad), Err(BrepV2Error::UnsupportedInterchange(reason))
            if reason == "ambiguous analytic pcurve orbit")
        );
        let bad = replace_once(raw, anchor, "#24=VECTOR('',#22,0.);");
        assert!(
            matches!(read_step(&bad), Err(BrepV2Error::UnsupportedInterchange(reason))
            if reason == "conical pcurve needs finite positive speed")
        );
    }
}

#[test]
fn apex_cone_seam_centimetres_and_scaled_direction_ratios_preserve_axial_chart() {
    let mm = read_step(RAW[1].1).unwrap();
    for cm in [
        include_str!("fixtures/apex-cone-r2-h2-242-cm.stp"),
        include_str!("fixtures/apex-cone-r2-h2-242-cm-axis-ratios.stp"),
    ] {
        let local = read_step(cm).unwrap();
        assert_eq!(local, mm);
        assert_eq!(
            read_step(&write_step(&local, StepSchema::Ap214).unwrap()).unwrap(),
            local
        );
    }
}
// Append to step_apex_cone_seam_tests.rs. Uses its RAW and replace_once.
#[test]
fn apex_cone_rim_checks_physical_lift_not_just_axial_quantization() {
    // This is a geometrically shallow axial height / steep tan(alpha),
    // independently authored by changing only the four geometry fields tied
    // to the rim radius and the semi-angle of the base r=h=2mm fixture.
    const ALPHA: &str = "1.5707913267948967";
    const RIM_MM: &str = "400000.00000691117";
    const GOOD_V: &str = "2.0000000000025";
    const BAD_V: &str = "2.00000000001";
    const SCALE: f64 = 0.001;

    let slope = ALPHA.parse::<f64>().unwrap().tan();
    // Broad range independent of any platform's last-bit tan rounding.
    assert!((199_999. ..=200_001.).contains(&slope));
    let lift = |raw_v: &str| {
        let dz = (raw_v.parse::<f64>().unwrap() * SCALE - 2. * SCALE).abs();
        // At fixed U this is an exact axial/radial formula, no sampled mesh.
        (dz, dz * slope.hypot(1.))
    };
    let (good_dz, good_lift) = lift(GOOD_V);
    let (bad_dz, bad_lift) = lift(BAD_V);
    assert!((0.49e-9..0.51e-9).contains(&good_lift));
    assert!((1.99e-9..2.01e-9).contains(&bad_lift));
    assert!(good_dz < bad_dz && bad_dz < 64. * f64::EPSILON);

    for (schema, raw) in RAW {
        let broad = replace_once(
            raw,
            "#16=CONICAL_SURFACE('apex conical surface',#14,0.,0.7853981633974483);",
            &format!("#16=CONICAL_SURFACE('apex conical surface',#14,0.,{ALPHA});"),
        );
        let broad = replace_once(
            &broad,
            "#9=CARTESIAN_POINT('',(2.,0.,0.));",
            &format!("#9=CARTESIAN_POINT('',({RIM_MM},0.,0.));"),
        );
        let broad = replace_once(
            &broad,
            "#18=DIRECTION('',(1.,0.,-1.));",
            &format!("#18=DIRECTION('',({RIM_MM},0.,-2.));"),
        );
        let broad = replace_once(
            &broad,
            "#35=CIRCLE('',#15,2.);",
            &format!("#35=CIRCLE('',#15,{RIM_MM});"),
        );
        let broad = replace_once(
            &broad,
            "#43=CIRCLE('',#42,2.);",
            &format!("#43=CIRCLE('',#42,{RIM_MM});"),
        );
        let reference = read_step(&broad).unwrap();
        let with_v = |v: &str| {
            replace_once(
                &broad,
                "#36=CARTESIAN_POINT('',(0.,2.));",
                &format!("#36=CARTESIAN_POINT('',(0.,{v}));"),
            )
        };

        let rounded = with_v(GOOD_V);
        parse(&rounded).unwrap();
        assert_eq!(
            read_step(&rounded).unwrap(),
            reference,
            "{schema:?}: quantized chart remains within 1nm of the true rim"
        );

        let displaced = with_v(BAD_V);
        parse(&displaced).unwrap();
        let result = read_step(&displaced);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason == "explicit chart curve disagrees with directed model edge or seam orbit"),
            "{schema:?}: nearly 2nm of authored geometric lift error: {result:?}"
        );
    }
}
