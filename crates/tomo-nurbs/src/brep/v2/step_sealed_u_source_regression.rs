// Place as a cfg(test) child of step_io.rs next to copied independent assets.
use super::*;
use crate::brep::v2::{measure::measure, validate::validate};

const RAW: [(StepSchema, &str, &str, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/u-prism-void-nominal-214-mm.stp"),
        include_str!("fixtures/u-prism-void-plus-one-eighth-mm-214-mm.stp"),
        include_str!("fixtures/u-prism-void-crossing-notched-material-214-mm.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/u-prism-void-nominal-242-mm.stp"),
        include_str!("fixtures/u-prism-void-plus-one-eighth-mm-242-mm.stp"),
        include_str!("fixtures/u-prism-void-crossing-notched-material-242-mm.stp"),
    ),
];

fn replace_once(raw: &str, before: &str, after: &str) -> String {
    assert_eq!(raw.matches(before).count(), 1, "{before}");
    raw.replacen(before, after, 1)
}

fn raw_plan(raw: &str) -> R<sealed_box_void_plan::SealedVoidPlan> {
    let d = parse(raw)?;
    let repr = d.args(386, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3)?;
    assert_eq!(repr[1].refs()?, [385]);
    let scale = d.scale(repr[2].id()?)?;
    assert_eq!(scale, 0.001);
    sealed_box_void_plan::certify_source_plan(&d, 385, scale)
}

fn with_private_support_origin(raw: &str, plane: bool, coord: &str) -> String {
    assert!(!raw.contains("#395="));
    // #40 is the U outer X boundary line with endpoint vertices y=0.
    // #136 is the U outer base plane frame at #13=(0,8000,0).
    let (old, new, point) = if plane {
        (
            "#136=AXIS2_PLACEMENT_3D('',#13,#134,#135);",
            "#136=AXIS2_PLACEMENT_3D('',#395,#134,#135);",
            format!("#395=CARTESIAN_POINT('',(0.,8000.,{coord}));"),
        )
    } else {
        (
            "#40=LINE('',#6,#39);",
            "#40=LINE('',#395,#39);",
            format!("#395=CARTESIAN_POINT('',(0.,{coord},0.));"),
        )
    };
    replace_once(raw, old, &format!("{point}\n{new}"))
}

#[test]
fn sealed_u_source_requires_exact_raw_line_and_plane_even_if_length_rebase_erases_error() {
    for (schema, raw, _, _) in RAW {
        let p = raw_plan(raw).unwrap();
        assert_eq!(
            (p.outer.shell, p.void_element.shell, p.wrapper),
            (252, 383, 384)
        );
        for plane in [false, true] {
            let same = with_private_support_origin(raw, plane, "0.");
            let slipped = with_private_support_origin(raw, plane, "5.E-324");
            let coord = |s| {
                let d = parse(s).unwrap();
                let p = d.triple(395, "CARTESIAN_POINT").unwrap();
                if plane {
                    p.z
                } else {
                    p.y
                }
            };
            assert_eq!(coord(&same).to_bits(), 0);
            assert_eq!(coord(&slipped).to_bits(), 1);
            assert_eq!(
                (coord(&same) * 0.001).to_bits(),
                (coord(&slipped) * 0.001).to_bits()
            );
            raw_plan(&same).unwrap();
            let reason = if plane {
                "sealed U cap or notch side disagrees with its exact authored outward PLANE"
            } else {
                "sealed box edge endpoints are not on the exact authored cardinal LINE"
            };
            let result = raw_plan(&slipped);
            assert!(
                matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e)) if e == reason),
                "{schema:?} plane={plane}: {result:?}"
            );
            let public = read_step(&slipped);
            assert!(
                matches!(&public, Err(BrepV2Error::UnsupportedInterchange(e)) if e == reason),
                "{schema:?} plane={plane}: public {public:?}"
            );
        }
    }
}

#[test]
fn sealed_u_source_distinguishes_notch_crossing_from_wrong_void_role() {
    for (schema, raw, fractional, crossing) in RAW {
        raw_plan(raw).unwrap();
        raw_plan(fractional).unwrap();
        parse(crossing).unwrap();
        let result = raw_plan(crossing);
        assert!(matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e))
            if e == "sealed U box cavity crosses or touches an authored notch side or outer boundary"),
            "{schema:?} independent cavity has valid corners and center, but crosses the notch: {result:?}");
        let wrong_role = replace_once(
            raw,
            "#384=ORIENTED_CLOSED_SHELL('sealed void boundary',*,#383,.F.);",
            "#384=ORIENTED_CLOSED_SHELL('sealed void boundary',*,#383,.T.);",
        );
        parse(&wrong_role).unwrap();
        let result = raw_plan(&wrong_role);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e))
            if e == "sealed void wrapper requires a derived face set and .F. orientation"),
            "{schema:?} wrong void wrapper role: {result:?}"
        );
    }
}

#[test]
fn sealed_u_public_reader_refuses_an_orphan_complex_void_wrapper() {
    const LINK: &str = "#394=SHAPE_DEFINITION_REPRESENTATION(#393,#386);";
    const ORPHAN: &str = concat!(
        "#395=(CLOSED_SHELL()CONNECTED_FACE_SET(*)ORIENTED_CLOSED_SHELL(#383,.F.)",
        "REPRESENTATION_ITEM('orphan wrapper')TOPOLOGICAL_REPRESENTATION_ITEM());",
    );

    for (schema, raw, _, _) in RAW {
        // Controls use the same valid complex units and representation context.
        read_step(raw).unwrap_or_else(|e| panic!("{schema:?} baseline: {e:?}"));
        let malformed = replace_once(raw, LINK, &format!("{LINK}\n{ORPHAN}"));
        let d = parse(&malformed).unwrap();
        assert_eq!(d.unique("ORIENTED_CLOSED_SHELL").unwrap(), 384);
        let partial = d
            .get(395)
            .unwrap()
            .list()
            .unwrap()
            .iter()
            .find(|v| v.is("ORIENTED_CLOSED_SHELL"))
            .unwrap();
        let args = partial.args("ORIENTED_CLOSED_SHELL", 2).unwrap();
        assert_eq!(args[0].id().unwrap(), 383);
        assert_eq!(args[1].sense().unwrap(), Orientation::Reversed);

        let result = read_step(&malformed);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e))
                if e == "complex topology is not supported for sealed STEP solids"),
            "{schema:?} orphan complex wrapper: {result:?}"
        );
    }
}

#[test]
fn sealed_u_public_reader_accepts_the_raw_owned_profiles_and_refuses_notch_crossing() {
    let mut originals = None;
    for (schema, raw, fractional, crossing) in RAW {
        let body = read_step(raw).unwrap_or_else(|e| panic!("{schema:?} nominal: {e:?}"));
        let perturbed =
            read_step(fractional).unwrap_or_else(|e| panic!("{schema:?} fractional: {e:?}"));
        for model in [&body, &perturbed] {
            let [outer, cavity] = model.shells.as_slice() else {
                panic!("{schema:?} expected exactly two owned shells");
            };
            assert_eq!((outer.kind, outer.faces.len()), (ShellKind::Outer, 10));
            assert_eq!((cavity.kind, cavity.faces.len()), (ShellKind::Void, 6));
            assert_eq!(
                (
                    model.vertices.len(),
                    model.edges.len(),
                    model.coedges.len(),
                    model.loops.len(),
                ),
                (24, 36, 72, 16)
            );
        }
        assert_ne!(body, perturbed);
        if let Some((first, second)) = &originals {
            assert_eq!(first, &body);
            assert_eq!(second, &perturbed);
        } else {
            originals = Some((body, perturbed));
        }

        let result = read_step(crossing);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e))
            if e == "sealed U box cavity crosses or touches an authored notch side or outer boundary"),
            "{schema:?} public notch crossing: {result:?}"
        );
    }
}

// Call from a future integration test only once actual U read+write is
// connected. This helper is intentionally not a #[test] or a fake read.
#[allow(dead_code)]
fn assert_sealed_u_public_roundtrip_and_frame(
    read_candidate: impl Fn(&str) -> R<BrepBodyV2>,
    write_candidate: impl Fn(&BrepBodyV2, StepSchema) -> R<String>,
) {
    for (schema, raw, fractional, _) in RAW {
        let model = read_candidate(raw).unwrap();
        validate(&model, 1e-9).unwrap();
        let m = measure(&model).unwrap();
        assert!((m.volume - 204.).abs() < 1e-10);
        assert!((m.area - 296.).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(413. / 102., 191. / 51., 2.)) < 1e-10);
        let exact = measure(&read_candidate(fractional).unwrap()).unwrap();
        assert!((exact.volume - 407999. / 2000.).abs() < 1e-10);
        assert!((exact.area - 296001. / 1000.).abs() < 1e-10);
        assert!(
            exact.centroid.distance(Vec3::new(
                26431967999. / 6527984000.,
                1527995. / 407999.,
                2.
            )) < 1e-10
        );

        let mut placed = model;
        placed.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(10., -2., 3.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        })
        .unwrap();
        let encoded = write_candidate(&placed, schema).unwrap();
        let reopened = read_candidate(&encoded).unwrap();
        assert_eq!(reopened, placed);
        let m = measure(&reopened).unwrap();
        assert!((m.volume - 204.).abs() < 1e-10 && (m.area - 296.).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(12., 209. / 102., 344. / 51.)) < 1e-10);
        assert_eq!(
            (m.bounds.min, m.bounds.max),
            (Vec3::new(10., -2., 3.), Vec3::new(14., 6., 11.))
        );
    }
}

#[test]
fn sealed_u_public_step_roundtrip_retains_both_shells_and_the_rigid_frame() {
    assert_sealed_u_public_roundtrip_and_frame(read_step, write_step);
}
