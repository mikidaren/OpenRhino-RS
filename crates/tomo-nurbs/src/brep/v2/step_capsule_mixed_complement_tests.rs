// Isolated raw-fixture regression. Call with the authored AP214 and AP242 strings.
// No fixture is copied or passed through write_step.
use super::{parse, read_step, BrepV2Error, RAW};

const FIRST: &str = "#285=TRIMMED_CURVE('',#241,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(3.141592653589793)),.T.,.PARAMETER.);";
const SECOND: &str = "#335=TRIMMED_CURVE('',#253,(PARAMETER_VALUE(3.141592653589793)),(PARAMETER_VALUE(6.283185307179586)),.T.,.PARAMETER.);";
const LAST: &str = "#517=SHAPE_DEFINITION_REPRESENTATION(#516,#509);";

fn once(src: &str, before: &str, after: &str) -> String {
    assert_eq!(src.matches(before).count(), 1, "{before}");
    src.replacen(before, after, 1)
}

pub fn true_complements(raw: &str) -> [(&'static str, String); 4] {
    // CW 2π→π and π→0 trace the wrong physical halves while preserving both
    // ordered endpoints. Only the 3D trim changes; chart links stay intact.
    let first_cw = once(raw, FIRST,
        "#285=TRIMMED_CURVE('',#241,(PARAMETER_VALUE(6.283185307179586)),(PARAMETER_VALUE(3.141592653589793)),.F.,.PARAMETER.);");
    let second_cw = once(raw, SECOND,
        "#335=TRIMMED_CURVE('',#253,(PARAMETER_VALUE(3.141592653589793)),(PARAMETER_VALUE(0.)),.F.,.PARAMETER.);");

    // A second pair leaves trims increasing and sense_agreement=.T. The new
    // basis has the same exact center, radius and +X direction, but -Z axis:
    // its positive u walks the complement without any reversed trim record.
    let neg_basis = |src: &str, center: &str| {
        let after = format!("{LAST}\n#518=DIRECTION('',(0.,0.,-1.));\n#519=AXIS2_PLACEMENT_3D('',{center},#518,#8);\n#520=CIRCLE('',#519,500.);");
        assert!(!src.contains("#518=") && !src.contains("#519=") && !src.contains("#520="));
        once(src, LAST, &after)
    };
    let first_neg = once(raw, FIRST, &FIRST.replace("#241", "#520"));
    let first_neg = neg_basis(&first_neg, "#239");
    let second_neg = once(raw, SECOND, &SECOND.replace("#253", "#520"));
    let second_neg = neg_basis(&second_neg, "#251");

    [
        ("first/CW", first_cw),
        ("second/CW", second_cw),
        ("first/increasing -Z basis", first_neg),
        ("second/increasing -Z basis", second_neg),
    ]
}

pub fn assert_true_complements_refused(raw: &str) {
    assert!(read_step(raw).is_ok(), "positive raw STEP must be admitted");
    // These link 3D boundary trims to both cap and sweep PCURVEs. Neither their
    // links nor the PCURVE geometry should move with the invalid 3D arc.
    let untouched = [
        "#297=SURFACE_CURVE('',#285,(#288,#296),.CURVE_3D.);",
        "#347=SURFACE_CURVE('',#335,(#338,#346),.CURVE_3D.);",
        "#288=PCURVE('',#11,#287);",
        "#296=PCURVE('',#250,#295);",
        "#338=PCURVE('',#11,#337);",
        "#346=PCURVE('',#262,#345);",
        "#250=SURFACE_OF_LINEAR_EXTRUSION('',#241,#249);",
        "#262=SURFACE_OF_LINEAR_EXTRUSION('',#253,#261);",
    ];
    for (name, mutant) in true_complements(raw) {
        for item in untouched {
            assert_eq!(raw.matches(item).count(), 1);
            assert_eq!(
                mutant.matches(item).count(),
                1,
                "{name}: changed support chart"
            );
        }
        assert!(
            matches!(
                read_step(&mutant),
                Err(BrepV2Error::UnsupportedInterchange(_))
            ),
            "{name}: expected interchange refusal, not malformed input or accepted geometry"
        );
    }
}

#[test]
fn capsule_mixed_rejects_complementary_circles_with_the_same_endpoints() {
    for (_, raw) in RAW {
        for (_, bad) in true_complements(raw) {
            parse(&bad).unwrap();
        }
        assert_true_complements_refused(raw);
    }
}
