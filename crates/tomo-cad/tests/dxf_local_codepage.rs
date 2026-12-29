//! Actual legacy source bytes, not UTF-8 carrying a legacy header label.
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy::RequireInsunits,
    exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence_local_decoded,
    exact_dxf_profile::{
        decode_local_dxf, inspect_exact_dxf_geometry, inspect_exact_dxf_geometry_local,
        label_locator::collect_all_dxf_label_locators_local,
    },
};

fn drawing(version: &str, page: &str, layer: &str, label: &str) -> String {
    format!(
        "0\r\nSECTION\r\n2\r\nHEADER\r\n9\r\n$ACADVER\r\n1\r\n{version}\r\n9\r\n$DWGCODEPAGE\r\n3\r\n{page}\r\n9\r\n$INSUNITS\r\n70\r\n4\r\n0\r\nENDSEC\r\n0\r\nSECTION\r\n2\r\nTABLES\r\n0\r\nLAYER\r\n2\r\n{layer}\r\n70\r\n0\r\n62\r\n7\r\n6\r\nCONTINUOUS\r\n0\r\nENDSEC\r\n0\r\nSECTION\r\n2\r\nENTITIES\r\n0\r\nLINE\r\n5\r\nA0\r\n8\r\n{layer}\r\n10\r\n1\r\n20\r\n2\r\n11\r\n3\r\n21\r\n4\r\n0\r\nTEXT\r\n5\r\nB0\r\n8\r\n{layer}\r\n10\r\n1\r\n20\r\n1\r\n40\r\n1\r\n1\r\n{label}\r\n0\r\nENDSEC\r\n0\r\nEOF\r\n"
    )
}

#[test]
fn legacy_gbk_and_windows_1252_match_modern_utf8_evidence() {
    for (encoder, declaration, layer, label) in [
        (encoding_rs::GBK, "ANSI_936", "建筑-墙", "电梯厅"),
        (encoding_rs::WINDOWS_1252, "ANSI_1252", "Étage", "Façade – café"),
    ] {
        let legacy = drawing("AC1015", declaration, layer, label);
        let (raw, _, malformed) = encoder.encode(&legacy);
        assert!(!malformed);
        assert!(std::str::from_utf8(&raw).is_err());
        assert!(inspect_exact_dxf_geometry(&raw, RequireInsunits).is_err());
        let source = decode_local_dxf(&raw).unwrap();
        assert!(source.is_transcoded());
        assert_eq!(source.source_encoding(), encoder.name());
        assert_eq!(source.original_bytes(), raw.as_ref());
        assert_eq!(source.text(), legacy);
        let exact = inspect_exact_dxf_geometry_local(&source, RequireInsunits).unwrap();
        let modern = drawing("AC1032", declaration, layer, label);
        let modern_exact = inspect_exact_dxf_geometry(modern.as_bytes(), RequireInsunits).unwrap();
        assert_eq!(exact.curves.len(), 1);
        assert_eq!(exact.curves[0].curve, modern_exact.curves[0].curve);
        let text = collect_all_dxf_label_locators_local(&source, RequireInsunits).unwrap();
        assert_eq!(text.rows.len(), 1);
        assert_eq!(text.rows[0].display_text.as_deref(), Some(label));
        assert_eq!(text.rows[0].effective_layer, layer);
        let evidence = prepare_reviewed_dxf_with_source_evidence_local_decoded(&source, RequireInsunits).unwrap();
        assert_eq!(evidence.original_source_bytes, raw.as_ref());
        assert_eq!(evidence.candidate.source_bytes, raw.len());
        assert_eq!(evidence.source_bindings.len(), 1);
    }
}

#[test]
fn modern_utf8_ignores_legacy_header_page_and_invalid_gbk_refuses() {
    let modern = drawing("AC1032", "ANSI_936", "建筑", "中文");
    let source = decode_local_dxf(modern.as_bytes()).unwrap();
    assert_eq!(source.source_encoding(), "UTF-8");
    assert!(!source.is_transcoded());
    assert_eq!(source.text(), modern);
    let mut malformed = drawing("AC1015", "ANSI_936", "0", "!?").into_bytes();
    let offset = malformed.windows(2).position(|w| w == b"!?").unwrap();
    malformed[offset] = 0x81;
    malformed[offset+1] = 0x20;
    assert!(decode_local_dxf(&malformed).is_err());
}
