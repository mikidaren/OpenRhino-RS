//! Candidate raw-only mutations. Call with a local experimental decoder;
//! this module does not require or activate the public read_step path.
use super::*;

const OUTER: &str = "#136=CLOSED_SHELL('outer closed shell',(#80,#91,#102,#113,#124,#135));";
const CAVITY: &str = "#267=CLOSED_SHELL('cavity closed shell',(#211,#222,#233,#244,#255,#266));";
const VOID: &str = "#268=ORIENTED_CLOSED_SHELL('sealed void boundary',*,#267,.F.);";
const LINK: &str = "#278=SHAPE_DEFINITION_REPRESENTATION(#277,#270);";
const INNER_FACES: [u64; 6] = [211, 222, 233, 244, 255, 266];
const INNER_LOOPS: [u64; 6] = [209, 220, 231, 242, 253, 264];
const INNER_USES: [u64; 24] = [
    205, 206, 207, 208, 216, 217, 218, 219, 227, 228, 229, 230, 238, 239, 240, 241, 249, 250, 251,
    252, 260, 261, 262, 263,
];

fn eol(raw: &str) -> (&str, &str) {
    raw.strip_suffix("\r\n")
        .map(|s| (s, "\r\n"))
        .or_else(|| raw.strip_suffix('\n').map(|s| (s, "\n")))
        .unwrap_or((raw, ""))
}

fn edit_line(raw: &str, before: &str, after: &str) -> String {
    let mut found = 0;
    let mut out = String::with_capacity(raw.len() + after.len());
    for physical in raw.split_inclusive('\n') {
        let (line, eol) = eol(physical);
        if line == before {
            found += 1;
            out.push_str(after);
        } else {
            out.push_str(line);
        }
        out.push_str(eol);
    }
    assert_eq!(found, 1, "expected one whole source record {before}");
    out
}

fn record(raw: &str, id: u64) -> &str {
    let prefix = format!("#{id}=");
    let mut lines = raw.lines().filter(|l| l.starts_with(&prefix));
    let line = lines.next().expect("missing source record");
    assert!(lines.next().is_none(), "duplicate source record {id}");
    line
}

/// The underlying cavity shell is wound inward coherently, then the original
/// .F. wrapper would turn it outward a second time. No open ring, wrong edge
/// sense, changed geometry, or unsupported FACE_OUTER_BOUND flag masks this.
pub(super) fn double_reverse_void(raw: &str) -> String {
    assert_eq!(record(raw, 268), VOID);
    let mut out = raw.to_owned();
    for id in INNER_FACES.into_iter().chain(INNER_USES) {
        let line = record(raw, id);
        let wanted = if INNER_FACES.contains(&id) {
            "ADVANCED_FACE('cavity:"
        } else {
            "ORIENTED_EDGE('cavity:"
        };
        assert!(line.contains(wanted));
        let flipped = if let Some(base) = line.strip_suffix(",.T.);") {
            format!("{base},.F.);")
        } else {
            assert!(INNER_USES.contains(&id));
            format!("{},.T.);", line.strip_suffix(",.F.);").unwrap())
        };
        out = edit_line(&out, line, &flipped);
    }
    for id in INNER_LOOPS {
        let line = record(raw, id);
        let (prefix, tail) = line.split_once(",(#").unwrap();
        assert!(prefix.contains("=EDGE_LOOP('cavity:"));
        let uses = tail.strip_suffix("));").unwrap();
        let mut id_seq = uses.split(",#").collect::<Vec<_>>();
        assert_eq!(id_seq.len(), 4);
        id_seq.reverse();
        out = edit_line(&out, line, &format!("{prefix},(#{}));", id_seq.join(",#")));
    }
    assert_eq!(record(&out, 268), VOID);
    out
}

fn whole_mm(text: &str) -> i64 {
    let (value, zero) = text.split_once('.').unwrap();
    assert!(!value.is_empty() && zero.bytes().all(|x| x == b'0'));
    value.parse().unwrap()
}

/// Move every actual referenced cavity coordinate as a rigid translation so
/// even its faces and line anchors remain exactly planar and centered.
/// Nothing intersects: the entire coherent cavity is outside the outer shell.
pub(super) fn wholly_outside_void(raw: &str) -> String {
    let mut out = raw.to_owned();
    for id in 137..=144 {
        let original = record(raw, id);
        let (label, xyz) = original.split_once("=CARTESIAN_POINT('',(").unwrap();
        let xyz = xyz.strip_suffix("));").unwrap();
        let [x, y, z] = xyz.split(',').collect::<Vec<_>>().try_into().unwrap();
        let (x, y, z) = (whole_mm(x), whole_mm(y), whole_mm(z));
        assert!(
            [1000, 3000].contains(&x) && [2000, 5000].contains(&y) && [1000, 3000].contains(&z)
        );
        let shifted = format!("{label}=CARTESIAN_POINT('',({}.,{y}.,{z}.));", x + 10000);
        out = edit_line(&out, original, &shifted);
    }
    out
}

pub(super) fn bad_sealed_cavity_cases(raw: &str) -> [(&'static str, String); 5] {
    let outer_alias = edit_line(
        raw,
        VOID,
        "#268=ORIENTED_CLOSED_SHELL('sealed void boundary',*,#136,.F.);",
    );
    let crossed = edit_line(
        &edit_line(
            raw,
            OUTER,
            "#136=CLOSED_SHELL('outer closed shell',(#211,#91,#102,#113,#124,#135));",
        ),
        CAVITY,
        "#267=CLOSED_SHELL('cavity closed shell',(#80,#222,#233,#244,#255,#266));",
    );
    let wrong_flag = edit_line(
        raw,
        VOID,
        "#268=ORIENTED_CLOSED_SHELL('sealed void boundary',*,#267,.T.);",
    );
    [
        ("coherent double reversal", double_reverse_void(raw)),
        ("outer shell alias", outer_alias),
        ("cross-assigned actual faces", crossed),
        ("wholly outside void", wholly_outside_void(raw)),
        ("wrapper flag true", wrong_flag),
    ]
}

/// Exact whole-mm cm rebase. The product shape still links to this same
/// ADVANCED_BREP_SHAPE_REPRESENTATION with the same geometric context #5.
pub(super) fn linked_centimetre_cavity(raw: &str) -> String {
    assert_eq!(record(raw, 278), LINK);
    let orig = "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
    let cm = "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.CENTI.,.METRE.));";
    let acc = "#4=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#1,'distance_accuracy_value','uncertainty');";
    let text = edit_line(
        &edit_line(raw, orig, cm),
        acc,
        &acc.replace("1.E-7", "1.E-8"),
    );
    let cm_number = |s: &str| {
        let n = whole_mm(s);
        assert_eq!(n % 10, 0);
        format!("{}.", n / 10)
    };
    let mut out = String::with_capacity(text.len());
    let (mut point_count, mut vector_count) = (0, 0);
    for raw_line in text.split_inclusive('\n') {
        let (line, eol) = eol(raw_line);
        if let Some((id, args)) = line.split_once("=CARTESIAN_POINT('',(") {
            let values = args
                .strip_suffix("));")
                .unwrap()
                .split(',')
                .collect::<Vec<_>>();
            assert_eq!(values.len(), 3);
            out.push_str(&format!(
                "{id}=CARTESIAN_POINT('',({}));",
                values
                    .into_iter()
                    .map(cm_number)
                    .collect::<Vec<_>>()
                    .join(",")
            ));
            point_count += 1;
        } else if let Some((id, args)) = line.split_once("=VECTOR('',") {
            let (direction, mag) = args.strip_suffix(");").unwrap().split_once(',').unwrap();
            assert!(direction.starts_with('#'));
            out.push_str(&format!("{id}=VECTOR('',{direction},{});", cm_number(mag)));
            vector_count += 1;
        } else {
            out.push_str(line);
        }
        out.push_str(eol);
    }
    assert_eq!((point_count, vector_count), (16, 24));
    assert_eq!(record(&out, 278), LINK);
    out
}

pub(super) fn assert_sealed_box_candidate_mutations(
    raw: &str,
    read_candidate: impl Fn(&str) -> Result<BrepBodyV2, BrepV2Error>,
) {
    let canonical = read_candidate(raw).expect("first admit unmodified raw sealed box");
    let cm = linked_centimetre_cavity(raw);
    for (text, scale) in [(raw, 0.001), (&cm, 0.01)] {
        let data = parse(text).unwrap();
        let root = data
            .args(270, "ADVANCED_BREP_SHAPE_REPRESENTATION", 3)
            .unwrap();
        assert_eq!(data.scale(root[2].id().unwrap()).unwrap(), scale);
        let product = data
            .args(278, "SHAPE_DEFINITION_REPRESENTATION", 2)
            .unwrap();
        assert_eq!(product[1].id().unwrap(), 270);
    }
    let equivalent = read_candidate(&cm).expect("same source geometry in exact cm encoding");
    assert_eq!(equivalent, canonical);
    for (case, mutant) in bad_sealed_cavity_cases(raw) {
        parse(&mutant).unwrap_or_else(|e| panic!("{case}: malformed syntax: {e:?}"));
        let result = read_candidate(&mutant);
        assert!(
            matches!(
                &result,
                Err(BrepV2Error::UnsupportedInterchange(_)
                    | BrepV2Error::UnsupportedGeometry { .. }
                    | BrepV2Error::InvalidGeometry { .. }
                    | BrepV2Error::InvalidTopology { .. })
            ),
            "{case}: expected typed geometry/ownership/orientation refusal, got {result:?}"
        );
    }
}
