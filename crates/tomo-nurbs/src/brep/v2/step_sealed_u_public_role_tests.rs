//! Public sealed-U import negatives against the independent AP214/AP242 positives.
use super::*;

const RAW: [(StepSchema, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/u-prism-void-nominal-214-mm.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/u-prism-void-nominal-242-mm.stp"),
    ),
];
const FACES: [u64; 6] = [327, 338, 349, 360, 371, 382];
const LOOPS: [u64; 6] = [325, 336, 347, 358, 369, 380];
const COEDGES: [u64; 24] = [
    321, 322, 323, 324, 332, 333, 334, 335, 343, 344, 345, 346, 354, 355, 356, 357, 365, 366, 367,
    368, 376, 377, 378, 379,
];
const OUTER: &str = "#252=CLOSED_SHELL('U outer closed shell',(#148,#163,#174,#185,#196,#207,#218,#229,#240,#251));";
const CAVITY: &str =
    "#383=CLOSED_SHELL('sealed cavity closed shell',(#327,#338,#349,#360,#371,#382));";
const REV_WRAPPER: &str = "#384=ORIENTED_CLOSED_SHELL('sealed void boundary',*,#383,.F.);";
const PRODUCT: &str = "#385=BREP_WITH_VOIDS('U block with sealed rectangular void',#252,(#384));";

fn record(raw: &str, id: u64) -> &str {
    let prefix = format!("#{id}=");
    let mut lines = raw.lines().filter(|line| line.starts_with(&prefix));
    let x = lines.next().unwrap();
    assert!(lines.next().is_none(), "duplicate record {id}");
    x
}

fn replace_once(raw: &str, from: &str, to: &str) -> String {
    assert_eq!(raw.matches(from).count(), 1, "{from}");
    raw.replacen(from, to, 1)
}

fn flipped_orientation(row: &str) -> String {
    if let Some(root) = row.strip_suffix(",.T.);") {
        format!("{root},.F.);")
    } else {
        format!("{},.T.);", row.strip_suffix(",.F.);").unwrap())
    }
}

fn coherent_double_flip(raw: &str) -> String {
    let mut changed = raw.to_owned();
    assert_eq!(record(raw, 384), REV_WRAPPER);
    for (ids, kind) in [
        (FACES.as_slice(), "ADVANCED_FACE('sealed cavity:"),
        (COEDGES.as_slice(), "ORIENTED_EDGE('sealed cavity:"),
    ] {
        for &id in ids {
            let row = record(raw, id);
            assert!(row.contains(kind), "{row}");
            changed = replace_once(&changed, row, &flipped_orientation(row));
        }
    }
    for id in LOOPS {
        let row = record(raw, id);
        let (prefix, tail) = row.split_once(",(#").unwrap();
        assert!(prefix.contains("=EDGE_LOOP('sealed cavity:"));
        let mut ids = tail
            .strip_suffix("));")
            .unwrap()
            .split(",#")
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 4);
        ids.reverse();
        changed = replace_once(&changed, row, &format!("{prefix},(#{}));", ids.join(",#")));
    }
    changed
}

fn verify_census_and_ids(a: &Data, b: &Data) {
    assert!(a.0.keys().eq(b.0.keys()));
    for (kind, expected) in [
        ("ADVANCED_FACE", 16),
        ("FACE_OUTER_BOUND", 16),
        ("EDGE_LOOP", 16),
        ("ORIENTED_EDGE", 72),
        ("EDGE_CURVE", 36),
        ("VERTEX_POINT", 24),
        ("CLOSED_SHELL", 2),
        ("ORIENTED_CLOSED_SHELL", 1),
        ("BREP_WITH_VOIDS", 1),
        ("ADVANCED_BREP_SHAPE_REPRESENTATION", 1),
        ("SHAPE_DEFINITION_REPRESENTATION", 1),
    ] {
        for d in [a, b] {
            assert_eq!(
                d.0.values().filter(|r| r.is(kind)).count(),
                expected,
                "{kind}"
            );
        }
    }
}

// Independently prove each modified cavity ring closes on the same
// topological vertex refs and each rail still has exactly two opposite uses.
fn assert_closed_reversed_cavity(d: &Data) {
    let mut senses = BTreeMap::<u64, Vec<Orientation>>::new();
    for (face_id, ring_id) in FACES.into_iter().zip(LOOPS) {
        let f = d.args(face_id, "ADVANCED_FACE", 4).unwrap();
        assert_eq!(f[3].sense().unwrap(), Orientation::Reversed);
        let [bound] = f[1].refs().unwrap().try_into().unwrap();
        let bound = d.args(bound, "FACE_OUTER_BOUND", 3).unwrap();
        assert_eq!(bound[1].id().unwrap(), ring_id);
        assert_eq!(bound[2].sense().unwrap(), Orientation::Forward);
        let uses = d.args(ring_id, "EDGE_LOOP", 2).unwrap()[1].refs().unwrap();
        assert_eq!(uses.len(), 4);
        let mut endpoints = Vec::new();
        for id in uses {
            let row = d.args(id, "ORIENTED_EDGE", 5).unwrap();
            let edge_id = row[3].id().unwrap();
            let sense = row[4].sense().unwrap();
            let edge = d.args(edge_id, "EDGE_CURVE", 5).unwrap();
            let (a, b) = (edge[1].id().unwrap(), edge[2].id().unwrap());
            endpoints.push(if sense == Orientation::Forward {
                (a, b)
            } else {
                (b, a)
            });
            senses.entry(edge_id).or_default().push(sense);
        }
        assert!((0..4).all(|i| endpoints[i].1 == endpoints[(i + 1) % 4].0));
    }
    assert_eq!(senses.len(), 12);
    assert!(senses.values().all(|v| v.len() == 2 && v[0] != v[1]));
}

fn check_normal_public_fixture(raw: &str, schema: StepSchema) {
    let b = read_step(raw).unwrap_or_else(|e| panic!("{schema:?} ordinary U fixture: {e}"));
    crate::brep::v2::validate::validate(&b, 1e-9).unwrap();
    assert_eq!(
        (
            b.shells.len(),
            b.faces.len(),
            b.edges.len(),
            b.vertices.len()
        ),
        (2, 16, 36, 24),
    );
    assert_eq!(
        b.shells
            .iter()
            .filter(|s| s.kind == ShellKind::Void)
            .count(),
        1,
    );
    let m = crate::brep::v2::measure::measure(&b).unwrap();
    assert!((m.volume - 204.).abs() < 1e-10 && (m.area - 296.).abs() < 1e-10);
}

#[test]
fn sealed_u_public_read_rejects_two_coherent_reversals_before_interpreting_void() {
    for (schema, raw) in RAW {
        let baseline = parse(raw).unwrap();
        check_normal_public_fixture(raw, schema);
        let text = coherent_double_flip(raw);
        let changed = parse(&text).unwrap();
        verify_census_and_ids(&baseline, &changed);
        assert_closed_reversed_cavity(&changed);
        assert_eq!(record(&text, 252), OUTER);
        assert_eq!(record(&text, 383), CAVITY);
        assert_eq!(record(&text, 384), REV_WRAPPER);
        assert_eq!(record(&text, 385), PRODUCT);
        let result = read_step(&text);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e))
            if e == "sealed box underlying CLOSED_SHELL must be outward before void orientation"),
            "{schema:?}, coherently reversed source must not be reversed twice: {result:?}"
        );
    }
}

#[test]
fn sealed_u_public_read_rejects_orphaned_void_wrapper_with_identical_census() {
    for (schema, raw) in RAW {
        let baseline = parse(raw).unwrap();
        check_normal_public_fixture(raw, schema);
        // #384 still exists and is valid, but is now orphaned. The sole void
        // slot instead refers directly to the ordinary outward #383 shell.
        let text = replace_once(
            raw,
            PRODUCT,
            "#385=BREP_WITH_VOIDS('U block with sealed rectangular void',#252,(#383));",
        );
        let changed = parse(&text).unwrap();
        verify_census_and_ids(&baseline, &changed);
        assert_eq!(
            raw.lines()
                .zip(text.lines())
                .filter(|(a, b)| a != b)
                .count(),
            1
        );
        assert_eq!(record(&text, 252), OUTER);
        assert_eq!(record(&text, 383), CAVITY);
        assert_eq!(record(&text, 384), REV_WRAPPER);
        let row = changed.args(385, "BREP_WITH_VOIDS", 3).unwrap();
        assert_eq!(row[2].refs().unwrap(), [383]); // orphaning, not duplication
        let result = read_step(&text);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(e))
            if e == "expected ORIENTED_CLOSED_SHELL with 4 fields"),
            "{schema:?}, one wrapper somewhere is not enough: {result:?}"
        );
    }
}
