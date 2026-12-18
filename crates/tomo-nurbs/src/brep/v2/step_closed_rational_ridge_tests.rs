//! Exercise exact weighted raw ingress after native certification is enabled.
use super::*;

#[test]
fn exact_three_halves_step_records_parse_and_reopen_publicly() {
    for (schema, raw) in [
        (
            StepSchema::Ap214,
            include_str!("fixtures/closed-ridge-rational-w1p5-214-mm.stp"),
        ),
        (
            StepSchema::Ap242,
            include_str!("fixtures/closed-ridge-rational-w1p5-242-mm.stp"),
        ),
    ] {
        let data = parse(raw).unwrap();
        let representation = data.unique("ADVANCED_BREP_SHAPE_REPRESENTATION").unwrap();
        let r = data
            .args(representation, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3)
            .unwrap();
        let scale = data.scale(r[2].id().unwrap()).unwrap();
        assert_eq!(scale, 0.001);
        let shell = data.unique("CLOSED_SHELL").unwrap();
        let faces = data.args(shell, "CLOSED_SHELL", 2).unwrap()[1]
            .refs()
            .unwrap();
        let supports = panel_strip::read_supports(&data, false, &faces, scale).unwrap();
        assert_eq!(supports, BTreeSet::from([30, 31]));

        let south = natural_surface(&data, 30, scale).unwrap();
        let north = natural_surface(&data, 31, scale).unwrap();
        let master = spline_curve(&data, 32, scale, false).unwrap();
        for (surface, expected) in [
            (&south, [1., 1., 1., 1.5, 1., 1.]),
            (&north, [1., 1., 1.5, 1., 1., 1.]),
        ] {
            assert_eq!(
                (
                    surface.degree_u,
                    surface.degree_v,
                    surface.num_u,
                    surface.num_v
                ),
                (2, 1, 3, 2)
            );
            assert_eq!(surface.knots_u, [0., 0., 0., 1., 1., 1.]);
            assert_eq!(surface.knots_v, [0., 0., 1., 1.]);
            assert!(surface
                .control_points
                .iter()
                .zip(expected)
                .all(|(point, weight): (_, f64)| point.weight.to_bits() == weight.to_bits()));
        }
        assert_eq!(master.degree, 2);
        assert_eq!(master.knots, [0., 0., 0., 1., 1., 1.]);
        assert_eq!(master.control_points.len(), 3);
        assert_eq!(master.control_points[1].weight.to_bits(), 1.5_f64.to_bits());
        for j in 0..3 {
            assert_eq!(master.control_points[j], south.control_points[2 * j + 1]);
            assert_eq!(master.control_points[j], north.control_points[2 * j]);
        }
        assert!(
            master
                .evaluate(0.25)
                .distance(Vec3::new(11. / 19., 1., 85. / 38.))
                < 1e-12
        );

        let wrapper = data.unique("SURFACE_CURVE").unwrap();
        assert_eq!(wrapper, 43);
        let sc = data.args(wrapper, "SURFACE_CURVE", 4).unwrap();
        assert_eq!(sc[1].id().unwrap(), 32);
        assert_eq!(sc[2].refs().unwrap(), [37, 42]);
        assert_eq!(sc[3].atom().unwrap(), ".CURVE_3D.");
        let edge = data.args(100, "EDGE_CURVE", 5).unwrap();
        assert_eq!(edge[0].string().unwrap(), "ridge:shared-master");
        assert_eq!(edge[3].id().unwrap(), wrapper);
        for (chart, owner, v) in [(37, 30, 1.), (42, 31, 0.)] {
            let (actual_owner, trace) = read_pcurve(&data, chart, scale, &supports).unwrap();
            assert_eq!(actual_owner, owner);
            let StepTrim2d::RuledIso { start, end, domain } = trace else {
                panic!("{schema:?}: missing owned polynomial ridge trace");
            };
            assert_eq!(start, [0., v]);
            assert_eq!(end, [1., v]);
            assert_eq!(domain, UNIT);
        }

        let body = read_step(raw).unwrap();
        let archive = serde_json::to_string(&body).unwrap();
        assert_eq!(
            crate::brep::v2::migrate::decode_v2_json(&archive).unwrap(),
            body
        );
        for target in [StepSchema::Ap214, StepSchema::Ap242] {
            let encoded = write_step(&body, target).unwrap();
            assert_eq!(read_step(&encoded).unwrap(), body);
        }
    }
}
