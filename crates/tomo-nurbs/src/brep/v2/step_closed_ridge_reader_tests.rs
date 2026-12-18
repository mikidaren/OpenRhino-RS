// Register in step_io.rs as a cfg(test) child module. Copy only the two
// independent positive fixture files into fixtures/; the bad owner is derived
// with a one-record guard. This deliberately requires real reader admission.
use super::*;
use crate::brep::v2::validate::validate;

const RAW: [(StepSchema, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/closed-ridge-polynomial-214-mm.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/closed-ridge-polynomial-242-mm.stp"),
    ),
];
const RIDGE: &str = "ridge:shared-master";
const EDGE_OWNERS: [(&str, [&str; 2]); 15] = [
    ("bs", ["floor", "wall:s"]),
    ("be", ["floor", "wall:e"]),
    ("bn", ["floor", "wall:n"]),
    ("bw", ["floor", "wall:w"]),
    ("p0", ["wall:s", "wall:w"]),
    ("p1", ["wall:e", "wall:s"]),
    ("p2", ["wall:e", "wall:n"]),
    ("p3", ["wall:n", "wall:w"]),
    ("ts", ["roof:s", "wall:s"]),
    ("te0", ["roof:s", "wall:e"]),
    ("te1", ["roof:n", "wall:e"]),
    ("tn", ["roof:n", "wall:n"]),
    ("tw1", ["roof:n", "wall:w"]),
    ("tw0", ["roof:s", "wall:w"]),
    (RIDGE, ["roof:n", "roof:s"]),
];

#[test]
fn closed_ridge_reads_independent_mm_shell_and_all_fifteen_dual_owners() {
    let mut first = None;
    for (schema, text) in RAW {
        assert!(
            text.contains("#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));")
                && text.contains("#37=PCURVE('',#30,#36);")
                && text.contains("#42=PCURVE('',#31,#41);")
                && text.contains("#100=EDGE_CURVE('ridge:shared-master',#25,#26,#43,.T.);"),
            "{schema:?}: wrong authored fixture"
        );
        assert_eq!(text.matches("=SURFACE_CURVE(").count(), 1);
        assert_eq!(text.matches("=PCURVE(").count(), 2);
        assert!(!text.contains("FACETED") && !text.contains("TESSELLATED"));
        let body = read_step(text).unwrap_or_else(|e| panic!("{schema:?}: {e:?}"));
        validate(&body, 1e-9).unwrap();
        assert_eq!(body.placement.frame(), Plane::xy());
        assert_eq!(
            (
                body.shells.len(),
                body.vertices.len(),
                body.edges.len(),
                body.faces.len(),
                body.loops.len(),
                body.coedges.len()
            ),
            (1, 10, 15, 7, 7, 30)
        );
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert_eq!(body.shells[0].id.0, "shell:roof-solid");

        let face_of = |id: &CoedgeId| {
            let ring = body.loops.iter().find(|l| l.coedges.contains(id)).unwrap();
            body.faces
                .iter()
                .find(|f| f.outer_loop.as_ref() == Some(&ring.id))
                .unwrap()
        };
        for (edge_id, expected) in EDGE_OWNERS {
            let edge = body.edges.iter().find(|e| e.id.0 == edge_id).unwrap();
            let users: Vec<_> = body.coedges.iter().filter(|c| c.edge == edge.id).collect();
            let [a, b] = users.as_slice() else {
                panic!("{edge_id} not shared exactly twice")
            };
            assert_eq!(a.twin.as_ref(), Some(&b.id), "{edge_id}");
            assert_eq!(b.twin.as_ref(), Some(&a.id), "{edge_id}");
            assert_ne!(a.orientation, b.orientation, "{edge_id}");
            let mut actual = [face_of(&a.id).id.0.as_str(), face_of(&b.id).id.0.as_str()];
            actual.sort_unstable();
            assert_eq!(actual, expected, "{edge_id}");
            if edge_id != RIDGE {
                assert!(matches!(&edge.curve, Curve3D::Line { .. }), "{edge_id}");
            }
        }

        let ridge = body.edges.iter().find(|e| e.id.0 == RIDGE).unwrap();
        let Curve3D::NurbsCurve { curve } = &ridge.curve else {
            panic!("ridge master lost")
        };
        assert_eq!(ridge.domain, UNIT);
        assert_eq!(curve.degree, 2);
        assert_eq!(curve.knots.as_slice(), &[0., 0., 0., 1., 1., 1.]);
        let (left, right) = (&ridge.start, &ridge.end);
        assert_eq!((left.0.as_str(), right.0.as_str()), ("rx0", "rx2"));
        assert_eq!(
            body.vertices
                .iter()
                .find(|v| &v.id == left)
                .unwrap()
                .position,
            Vec3::new(0., 1., 2.)
        );
        assert_eq!(
            body.vertices
                .iter()
                .find(|v| &v.id == right)
                .unwrap()
                .position,
            Vec3::new(2., 1., 2.)
        );

        for (name, tag, sense, start, end, v) in [
            (
                "roof:s",
                "coedge:roof:s:2",
                Orientation::Reversed,
                [1., 1.],
                [0., 1.],
                1.,
            ),
            (
                "roof:n",
                "coedge:roof:n:0",
                Orientation::Forward,
                [0., 0.],
                [1., 0.],
                0.,
            ),
        ] {
            let coedge = body.coedges.iter().find(|c| c.id.0 == tag).unwrap();
            assert_eq!(coedge.edge, ridge.id);
            assert_eq!(coedge.orientation, sense);
            assert_eq!(
                coedge.pcurve,
                PCurve2D::Line {
                    start,
                    end,
                    domain: UNIT
                }
            );
            let face = face_of(&coedge.id);
            assert_eq!(face.id.0, name);
            assert_eq!(face.orientation, Orientation::Forward);
            assert_eq!(face.domain, SurfaceDomain { u: UNIT, v: UNIT });
            let Surface3D::NurbsSurface { surface } = &face.surface else {
                panic!("roof lost")
            };
            assert_eq!(
                (
                    surface.degree_u,
                    surface.degree_v,
                    surface.num_u,
                    surface.num_v
                ),
                (2, 1, 3, 2)
            );
            assert!(surface.control_points.iter().all(|c| c.weight == 1.));
            for (u, expected) in [
                (0., Vec3::new(0., 1., 2.)),
                (0.25, Vec3::new(0.5, 1., 2.1875)),
                (0.5, Vec3::new(1., 1., 2.25)),
                (1., Vec3::new(2., 1., 2.)),
            ] {
                assert!(curve.evaluate(u).distance(expected) <= 1e-12);
                assert!(surface.evaluate(u, v).distance(expected) <= 1e-12);
            }
        }
        if let Some(previous) = &first {
            assert_eq!(previous, &body, "only the schema header differs");
        }
        first = Some(body);
    }
}

#[test]
fn closed_ridge_refuses_two_charts_owned_by_the_same_face() {
    const VALID: &str = "#42=PCURVE('',#31,#41);";
    const BAD: &str = "#42=PCURVE('',#30,#41);";
    for (schema, text) in RAW {
        assert!(read_step(text).is_ok(), "{schema:?} positive fixture");
        assert_eq!(text.lines().filter(|line| *line == VALID).count(), 1);
        let wrong_owner = text.replacen(VALID, BAD, 1);
        // The 3D curve, U/V trim geometry, orientations, and both chart
        // definitions are unchanged; only one support association is wrong.
        parse(&wrong_owner).unwrap();
        let result = read_step(&wrong_owner);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(_))),
            "{schema:?}: wrong ridge ownership was not a typed STEP refusal: {result:?}"
        );
    }
}

#[test]
fn closed_ridge_writer_replays_strict_archive_and_both_independent_steps() {
    use crate::brep::v2::migrate::decode_v2_json;

    for (source_schema, raw) in RAW {
        let source = read_step(raw).unwrap();
        let archive = serde_json::to_string(&source).unwrap();
        let b = decode_v2_json(&archive).unwrap();
        assert_eq!(b, source);
        for output_schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let step = write_step(&b, output_schema).unwrap();
            assert_eq!(step.matches("=SURFACE_CURVE(").count(), 1);
            assert_eq!(step.matches("=PCURVE(").count(), 2);
            assert!(!step.contains("SEAM_CURVE(") && !step.contains("FACETED_BREP("));
            let data = parse(&step).unwrap();
            let wrapper = data.unique("SURFACE_CURVE").unwrap();
            let sc = data.args(wrapper, "SURFACE_CURVE", 4).unwrap();
            assert_eq!(sc[3].atom().unwrap(), ".CURVE_3D.");
            let actual = data
                .0
                .iter()
                .find_map(|(_, row)| {
                    let edge = row.args("EDGE_CURVE", 5).ok()?;
                    (edge[0].string().ok()? == RIDGE).then_some(edge)
                })
                .unwrap();
            assert_eq!(actual[3].id().unwrap(), wrapper);
            let support_for = |name| {
                data.0
                    .values()
                    .find_map(|row| {
                        let f = row.args("ADVANCED_FACE", 4).ok()?;
                        (f[0].string().ok()? == name).then(|| f[2].id().unwrap())
                    })
                    .unwrap()
            };
            let expected = BTreeSet::from([support_for("roof:s"), support_for("roof:n")]);
            let ids = sc[2].refs().unwrap();
            let owners: BTreeSet<_> = ids
                .iter()
                .map(|&id| data.args(id, "PCURVE", 3).unwrap()[1].id().unwrap())
                .collect();
            assert_eq!(owners, expected);
            let reopened = read_step(&step).unwrap();
            assert_eq!(reopened, b, "{source_schema:?} -> {output_schema:?}");
            assert_eq!(serde_json::to_string(&reopened).unwrap(), archive);
            assert_eq!(write_step(&reopened, output_schema).unwrap(), step);
        }
    }
}

#[test]
fn closed_ridge_writer_refuses_coherent_but_noncertified_ridge_weight() {
    let mut body = read_step(RAW[0].1).unwrap();
    for (owner, control) in [("roof:s", 3), ("roof:n", 2)] {
        let face = body.faces.iter_mut().find(|f| f.id.0 == owner).unwrap();
        let Surface3D::NurbsSurface { surface } = &mut face.surface else {
            panic!("missing roof");
        };
        surface.control_points[control].weight = 1.5_f64.next_up();
    }
    let edge = body.edges.iter_mut().find(|e| e.id.0 == RIDGE).unwrap();
    let Curve3D::NurbsCurve { curve } = &mut edge.curve else {
        panic!("missing ridge master");
    };
    curve.control_points[1].weight = 1.5_f64.next_up();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert!(
            matches!(write_step(&body, schema), Err(BrepV2Error::UnsupportedGeometry { operation: "closed_ridge", reason }) if reason.contains("only the exact certified"))
        );
    }
}

#[test]
fn closed_ridge_unit_writer_does_not_change_a_single_legacy_byte() {
    let old = [
        (
            StepSchema::Ap214,
            include_str!("fixtures/closed-ridge-unit-writer-baseline-214.stp"),
        ),
        (
            StepSchema::Ap242,
            include_str!("fixtures/closed-ridge-unit-writer-baseline-242.stp"),
        ),
    ];
    for (input_schema, raw) in RAW {
        let model = read_step(raw).unwrap();
        for (output_schema, previous_writer) in old {
            assert_eq!(
                write_step(&model, output_schema).unwrap().as_bytes(),
                previous_writer.as_bytes(),
                "{input_schema:?} -> {output_schema:?}"
            );
        }
    }
}
