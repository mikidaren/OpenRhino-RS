//! In-memory raw fixture mutations. Place in step_io.rs as a cfg(test) child.
//! Call these helpers once the rational closed ridge product reader is admitted.
//! Only the two independent AP214/AP242 millimetre positives need be checked in.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum EquivalentLengthUnit {
    Centimetre,
    Metre,
}
impl EquivalentLengthUnit {
    fn parts(self) -> (&'static str, i64, &'static str, f64) {
        match self {
            Self::Centimetre => (".CENTI.", 10, "1.E-8", 0.01),
            Self::Metre => ("$", 1000, "1.E-10", 1.),
        }
    }
}

fn parts(raw_line: &str) -> (&str, &str) {
    if let Some(line) = raw_line.strip_suffix("\r\n") {
        (line, "\r\n")
    } else if let Some(line) = raw_line.strip_suffix('\n') {
        (line, "\n")
    } else {
        (raw_line, "")
    }
}

fn edit_exact(raw: &str, expected: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(raw.len() + replacement.len());
    let mut matches = 0;
    for raw_line in raw.split_inclusive('\n') {
        let (line, eol) = parts(raw_line);
        if line == expected {
            matches += 1;
            out.push_str(replacement);
        } else {
            out.push_str(line);
        }
        out.push_str(eol);
    }
    assert_eq!(matches, 1, "expected one exact fixture record: {expected}");
    out
}

const NORTH: &str = "#31=(BOUNDED_SURFACE()B_SPLINE_SURFACE(2,1,((#15,#14),(#28,#29),(#16,#13)),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS((3,3),(2,2),(0.,1.),(0.,1.),.PIECEWISE_BEZIER_KNOTS.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(((1.,1.),(1.5,1.),(1.,1.)))REPRESENTATION_ITEM('roof north rational')SURFACE());";
const MASTER: &str = "#32=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#15,#28,#16),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.PIECEWISE_BEZIER_KNOTS.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,1.5,1.))REPRESENTATION_ITEM('one rational quadratic ridge'));";

pub(super) fn wrong_ownership_and_weight(raw: &str) -> [(&'static str, String); 4] {
    // Independent exact next-down literal; endpoints, XYZ poles, unrelated
    // supports, and UV stay unchanged. A 1e-9 sampled gap test cannot see it.
    assert_eq!(1.4999999999999998_f64, 1.5_f64.next_down());
    let north = edit_exact(raw, NORTH, &NORTH.replacen("1.5", "1.4999999999999998", 1));
    let master = edit_exact(
        raw,
        MASTER,
        &MASTER.replacen("1.5", "1.4999999999999998", 1),
    );
    let duplicate = edit_exact(raw, "#42=PCURVE('',#31,#41);", "#42=PCURVE('',#30,#41);");
    let swapped = edit_exact(
        &edit_exact(raw, "#42=PCURVE('',#31,#41);", "#42=PCURVE('',#30,#41);"),
        "#37=PCURVE('',#30,#36);",
        "#37=PCURVE('',#31,#36);",
    );
    [
        ("north shared pole weight", north),
        ("standalone ridge master weight", master),
        ("duplicate chart owner", duplicate),
        ("distinct owners, wrong V sides", swapped),
    ]
}

// All original physical fixture coordinates/magnitudes are exact nonnegative
// integers in mm. Fail if a future fixture changes that compact source
// contract instead of accidentally remapping a noninteger geometry field.
fn convert_authored_integral_mm(raw: &str, denominator: i64) -> String {
    let (prefix, decimals) = raw.split_once('.').expect("authored decimal");
    assert!(decimals.bytes().all(|c| c == b'0'));
    let i: i64 = prefix.parse().unwrap();
    assert!(i >= 0);
    let n = i / denominator;
    let r = i % denominator;
    if r == 0 {
        format!("{n}.")
    } else {
        let width = if denominator == 10 { 1 } else { 3 };
        let fractional = format!("{r:0width$}");
        format!("{n}.{}", fractional.trim_end_matches('0'))
    }
}

pub(super) fn legal_length_rebase(raw: &str, target: EquivalentLengthUnit) -> String {
    let (prefix, denominator, uncertainty, _) = target.parts();
    let source_unit = "#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
    let target_unit = format!("#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT({prefix},.METRE.));");
    let acc = "#5=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#2,'distance_accuracy_value','uncertainty');";
    let text = edit_exact(
        &edit_exact(raw, source_unit, &target_unit),
        acc,
        &acc.replace("1.E-7", uncertainty),
    );
    let mut out = String::with_capacity(text.len());
    let mut spatial_points = 0;
    let mut uv_points = 0;
    let mut vectors = 0;
    for raw_line in text.split_inclusive('\n') {
        let (line, eol) = parts(raw_line);
        if let Some((key, rest)) = line.split_once("=CARTESIAN_POINT('',(") {
            let xyz = rest.strip_suffix("));").unwrap();
            let axes: Vec<_> = xyz.split(',').collect();
            match axes.len() {
                3 => {
                    let xyz = axes
                        .into_iter()
                        .map(|v| convert_authored_integral_mm(v, denominator))
                        .collect::<Vec<_>>()
                        .join(",");
                    out.push_str(&format!("{key}=CARTESIAN_POINT('',({xyz}));"));
                    spatial_points += 1;
                }
                // Dimensionless ridge UV coordinates (and knot parameters,
                // weights, direction ratios) are byte-for-byte unchanged.
                2 => {
                    out.push_str(line);
                    uv_points += 1;
                }
                _ => panic!("unexpected coordinate tuple: {line}"),
            }
        } else if let Some((key, rest)) = line.split_once("=VECTOR('',") {
            let data = rest.strip_suffix(");").unwrap();
            let (direction, magnitude) = data.split_once(',').unwrap();
            assert!(direction.starts_with('#'));
            let value = convert_authored_integral_mm(magnitude, denominator);
            out.push_str(&format!("{key}=VECTOR('',{direction},{value});"));
            vectors += 1;
        } else {
            out.push_str(line);
        }
        out.push_str(eol);
    }
    assert_eq!((spatial_points, uv_points, vectors), (13, 4, 14));
    out
}

fn scale(raw: &str) -> f64 {
    let d = parse(raw).unwrap();
    let id = d.unique("ADVANCED_BREP_SHAPE_REPRESENTATION").unwrap();
    let rep = d.args(id, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3).unwrap();
    d.scale(rep[2].id().unwrap()).unwrap()
}

pub(super) fn assert_millimetre_centimetre_metre_invariant(raw: &str) {
    assert_eq!(scale(raw), 0.001);
    let body = read_step(raw).expect("first admit independently authored rational mm fixture");
    for unit in [
        EquivalentLengthUnit::Centimetre,
        EquivalentLengthUnit::Metre,
    ] {
        let variant = legal_length_rebase(raw, unit);
        assert_eq!(scale(&variant), unit.parts().3);
        assert_eq!(
            read_step(&variant).unwrap(),
            body,
            "{unit:?}: not unit invariant"
        );
    }
}

pub(super) fn assert_bad_ridge_bindings_refused(raw: &str) {
    assert!(
        read_step(raw).is_ok(),
        "first admit independently authored rational mm fixture"
    );
    for (case, mutant) in wrong_ownership_and_weight(raw) {
        assert!(parse(&mutant).is_ok(), "{case}: malformed syntax");
        let result = read_step(&mutant);
        let typed = if case.contains("weight") {
            matches!(
                &result,
                Err(BrepV2Error::UnsupportedInterchange(_)
                    | BrepV2Error::UnsupportedGeometry { .. })
            )
        } else {
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(_)))
        };
        assert!(typed, "{case}: {result:?}");
    }
}
