use std::{fmt::Write, time::Instant};
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_profile::source_audit::{
        inspect_dxf_source_audit, inspect_dxf_source_audit_page,
        paper_space::inspect_paper_space_page,
    },
};

const POLICY: ExactDxfUnitPolicy = ExactDxfUnitPolicy::RequireInsunits;

#[test]
fn full_and_paged_evidence_from_40_mib_architectural_notes() {
    const MODEL: usize = 27_800;
    const PAPER: usize = 720;
    let mut source = String::with_capacity(46 * 1024 * 1024);
    source.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let note = "Generic construction annotation. Dimensions in millimetres. ".repeat(4);
    for i in 1..=MODEL {
        writeln!(
            source,
            "0\nMTEXT\n5\n{i:X}\n8\n0\n10\n{}\n20\n{}\n30\n0\n40\n180\n41\n2400",
            i % 317 * 600,
            i / 317 * 800,
        )
        .unwrap();
        for _ in 0..6 {
            writeln!(source, "3\n{note}").unwrap();
        }
        writeln!(source, "1\n  Detail note {i}  ").unwrap();
    }
    for i in (MODEL + 1)..=(MODEL + PAPER) {
        writeln!(source, "0\nTEXT\n5\n{i:X}\n67\n1\n410\nSheet 1\n1\n  Sheet note {i}  ").unwrap();
    }
    source.push_str("0\nENDSEC\n0\nEOF\n");
    assert!(source.len() > 40 * 1024 * 1024);

    let start = Instant::now();
    let full = inspect_dxf_source_audit(source.as_bytes(), POLICY).unwrap();
    let full_ms = start.elapsed().as_millis();
    assert_eq!(full.reachable_model_annotations.len(), MODEL);
    assert_eq!(full.exact_omitted, MODEL + PAPER);
    assert!(!full.exact_profile_complete);
    assert_eq!(full.source_bytes, source.len());
    let tail_start = MODEL - 4;
    let expected_tail = full.reachable_model_annotations[tail_start..].to_vec();
    assert_eq!(expected_tail.last().unwrap().source.handle, format!("{MODEL:X}"));
    assert_eq!(expected_tail.last().unwrap().annotation.fields.last().unwrap().1,
        format!("  Detail note {MODEL}  "));
    drop(full);

    let start = Instant::now();
    let tail = inspect_dxf_source_audit_page(source.as_bytes(), POLICY, tail_start, 8).unwrap();
    let tail_ms = start.elapsed().as_millis();
    assert_eq!(tail.reachable_annotation_count, MODEL);
    assert!(tail.next_offset.is_none());
    assert_eq!(tail.report.reachable_model_annotations, expected_tail);

    let start = Instant::now();
    let paper = inspect_paper_space_page(source.as_bytes(), POLICY, 516, 32).unwrap();
    let paper_ms = start.elapsed().as_millis();
    assert_eq!(paper.record_count, PAPER);
    assert_eq!(paper.next_offset, Some(548));
    assert_eq!(paper.report.records.len(), 32);
    assert_eq!(paper.report.records[0].handle.as_deref(),
        Some(format!("{:X}", MODEL + 517).as_str()));
    assert!(paper.report.records.windows(2).all(|rows| rows[0].line < rows[1].line));
    eprintln!(
        "large DXF evidence: bytes={} model={MODEL} paper={PAPER}, full={full_ms}ms tail={tail_ms}ms paper-page={paper_ms}ms",
        source.len()
    );
}

#[test]
fn bad_tail_does_not_produce_a_successful_first_page() {
    let broken = b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\nA\n67\n1\n1\nValid sheet\n0\nTEXT\n5\nB\n67\n1\n410\nModel\n1\nInvalid sheet\n0\nENDSEC\n0\nEOF\n";
    let err = inspect_paper_space_page(broken, POLICY, 0, 1).unwrap_err();
    assert!(err.to_string().contains("contradictory paper-space"));
}
