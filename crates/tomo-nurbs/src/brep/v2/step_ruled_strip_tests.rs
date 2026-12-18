use super::*;
use crate::brep::v2::{migrate::decode_v2_json, sweep_extrude::create_ruled_strip};

const AP214: &str = include_str!("fixtures/ruled-strip-214-mm.stp");
const AP242: &str = include_str!("fixtures/ruled-strip-242-mm.stp");

fn native() -> BrepBodyV2 {
    let station = |y: f64, r: f64| {
        crate::NurbsCurve::new(
            2,
            vec![2., 2., 2., 6., 6., 6.],
            [(-r, r, 1.), (0., 2. * r, 0.75), (r, r, 1.)]
                .map(|(x, z, w)| crate::ControlPoint::new(Vec3::new(x, y, z), w))
                .to_vec(),
            false,
        )
        .unwrap()
    };
    create_ruled_strip(
        BodyId("native rational roof".into()),
        &[station(0., 2.), station(3., 3.), station(6., 2.5)],
        1e-9,
    )
    .unwrap()
}

#[test]
fn ruled_strip_step_independent_ap_roundtrips_true_seam() {
    for b in [
        read_step(AP214).unwrap(),
        read_step(AP242).unwrap(),
        native(),
    ] {
        assert_eq!(
            (
                b.shells.len(),
                b.faces.len(),
                b.edges.len(),
                b.vertices.len()
            ),
            (1, 2, 7, 6)
        );
        let twins = b
            .coedges
            .iter()
            .filter(|c| c.twin.is_some())
            .collect::<Vec<_>>();
        assert_eq!(twins.len(), 2);
        assert_eq!(twins[0].edge, twins[1].edge);
        let e = b.edges.iter().find(|e| e.id == twins[0].edge).unwrap();
        let Curve3D::NurbsCurve { curve } = &e.curve else {
            panic!("ridge was approximated")
        };
        assert_eq!(curve.knots, [2., 2., 2., 6., 6., 6.]);
        assert_eq!(curve.control_points[1].weight, 0.75);
        assert!(
            curve
                .evaluate(3.)
                .distance(Vec3::new(-48. / 29., 3., 114. / 29.))
                < 1e-12
        );
        let archive = serde_json::to_string(&b).unwrap();
        assert_eq!(decode_v2_json(&archive).unwrap(), b);
        for opt in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, opt).unwrap();
            let data = parse(&s).unwrap();
            assert_eq!(data.0.values().filter(|x| x.is("SURFACE_CURVE")).count(), 1);
            assert_eq!(data.0.values().filter(|x| x.is("PCURVE")).count(), 2);
            assert!(!s.contains("SEAM_CURVE") && !s.contains("TESSELLATED"));
            let reopened = read_step(&s).unwrap();
            assert_eq!(reopened, b);
            assert_eq!(write_step(&reopened, opt).unwrap(), s);
        }
    }
}

fn once(s: &str, old: &str, new: &str) -> String {
    assert_eq!(s.matches(old).count(), 1);
    s.replacen(old, new, 1)
}

fn without(s: &str, lo: u32, hi: u32) -> String {
    s.lines()
        .filter(|l| !(lo..=hi).any(|id| l.starts_with(&format!("#{id}="))))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn ruled_strip_step_requires_both_associations_and_the_full_master_chart() {
    for src in [AP214, AP242] {
        let positive = read_step(src).unwrap();
        let order = once(src, "(#31,#36),.CURVE_3D.", "(#36,#31),.CURVE_3D.");
        assert_eq!(read_step(&order).unwrap(), positive);
        let half = once(src, "(#31,#36),.CURVE_3D.", "(#31),.CURVE_3D.");
        let half = without(&half, 32, 36);
        let bare = once(
            src,
            "#39=EDGE_CURVE('section-1',#18,#19,#37,.T.);",
            "#39=EDGE_CURVE('section-1',#18,#19,#23,.T.);",
        );
        let bare = without(&bare, 27, 37);
        let swapped = once(src, "#31=PCURVE('',#25,#30);", "#31=PCURVE('',#26,#30);");
        let swapped = once(
            &swapped,
            "#36=PCURVE('',#26,#35);",
            "#36=PCURVE('',#25,#35);",
        );
        let bad_param = once(
            src,
            "'iso1',1,(#32,#33),.UNSPECIFIED.,.F.,.F.,(2,2),(2.,6.),",
            "'iso1',1,(#32,#33),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),",
        );
        for (s, reason) in [
            (half, "two distinct actual surface owners"),
            (bare, "one actual shared edge with both explicit charts"),
            (swapped, "wrong owned side or master parameter domain"),
            (bad_param, "affine full-master UV chart"),
        ] {
            assert!(parse(&s).is_ok());
            assert!(
                matches!(read_step(&s),Err(BrepV2Error::UnsupportedInterchange(reason_)) if reason_.contains(reason)),
                "{reason}: {:?}",
                read_step(&s).err()
            );
        }
        let weight = once(
            src,
            "RATIONAL_B_SPLINE_CURVE((1.,0.75,1.))REPRESENTATION_ITEM('1')",
            "RATIONAL_B_SPLINE_CURVE((1.,0.7500000000000001,1.))REPRESENTATION_ITEM('1')",
        );
        assert!(parse(&weight).is_ok());
        assert!(
            matches!(read_step(&weight),Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("master has different exact"))
        );
    }
}

#[test]
fn ruled_strip_step_rejects_rational_speed_at_fixed_ends_and_knots() {
    let old="#34=B_SPLINE_CURVE_WITH_KNOTS('iso1',1,(#32,#33),.UNSPECIFIED.,.F.,.F.,(2,2),(2.,6.),.UNSPECIFIED.);";
    for raw in [AP214, AP242] {
        let changed=once(raw,old,"#34=(BOUNDED_CURVE()B_SPLINE_CURVE(1,(#32,#33),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((2,2),(2.,6.),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,0.75))REPRESENTATION_ITEM('iso1'));");
        let file = parse(&changed).unwrap();
        let uv = spline_curve(&file, 34, 1., true).unwrap();
        assert_eq!(uv.knots, [2., 2., 6., 6.]);
        assert_eq!(uv.start_point(), Vec3::new(2., 0., 0.));
        assert_eq!(uv.end_point(), Vec3::new(6., 0., 0.));
        assert!((uv.evaluate(4.).x - 26. / 7.).abs() < 1e-12);
        assert!(
            matches!(read_step(&changed),Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("polynomial absolute-parameter trace"))
        );
        let close = once(
            &changed,
            "RATIONAL_B_SPLINE_CURVE((1.,0.75))",
            "RATIONAL_B_SPLINE_CURVE((1.,1.00000000000000001))",
        );
        assert!(parse(&close).is_ok());
        assert!(
            matches!(read_step(&close),Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("polynomial absolute-parameter trace"))
        );
    }
}

#[test]
fn ruled_strip_step_rejects_distant_support_with_hidden_line_drift() {
    let old = "#43=LINE('',#7,#42);";
    let adjusted="#900=CARTESIAN_POINT('',(-333333333335333.333333333,1.E15,333333333335343.333333333));\n#43=LINE('',#900,#42);";
    for raw in [AP214, AP242] {
        let mutant = once(raw, old, adjusted);
        let parsed = parse(&mutant).unwrap();
        let anchor = parsed.triple(900, "CARTESIAN_POINT").unwrap() * 0.001;
        let start = parsed.triple(7, "CARTESIAN_POINT").unwrap() * 0.001;
        let direction = parsed.triple(41, "DIRECTION").unwrap().normalize();
        let from = start - anchor;
        let residual = from.cross(direction).length();
        assert!(residual > 0.001 && residual <= 128. * f64::EPSILON * from.length());
        assert!(
            matches!(read_step(&mutant),Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("both rail vertices on the STEP line within 1 nm"))
        );
    }
}
