//! Actual mixed raw bytes in a modern DXF, never rewritten onto disk.
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy::RequireInsunits,
    exact_dxf_profile::{
        decode_local_dxf, decode_local_dxf_evidence, inspect_exact_dxf_geometry,
        inspect_exact_dxf_source_pages_evidence, read_exact_dxf_geometry,
    },
};

fn drawing(version: &str) -> Vec<u8> {
    let mut raw = format!("0\r\nSECTION\r\n2\r\nHEADER\r\n9\r\n$ACADVER\r\n1\r\n{version}\r\n9\r\n$DWGCODEPAGE\r\n3\r\nANSI_936\r\n9\r\n$INSUNITS\r\n70\r\n4\r\n0\r\nENDSEC\r\n0\r\nSECTION\r\n2\r\nENTITIES\r\n0\r\nLINE\r\n5\r\nA0\r\n8\r\n0\r\n10\r\n1\r\n20\r\n2\r\n11\r\n3\r\n21\r\n4\r\n0\r\nTEXT\r\n5\r\nB0\r\n8\r\n0\r\n10\r\n1\r\n20\r\n1\r\n40\r\n1\r\n1\r\n").into_bytes();
    raw.extend_from_slice(&[0xbd, 0xa8, 0xd6, 0xfe]); // 建筑
    raw.extend_from_slice(
        b"\r\n0\r\nTEXT\r\n5\r\nB1\r\n8\r\n0\r\n10\r\n2\r\n20\r\n3\r\n40\r\n1\r\n1\r\n",
    );
    raw.extend_from_slice(&[0x81, 0x20, 0xff]);
    raw.extend_from_slice(b"\r\n0\r\nENDSEC\r\n0\r\nEOF\r\n");
    raw
}

#[test]
fn all_modern_versions_retain_exact_geometry_with_local_uncertified_text() {
    for version in ["AC1021", "AC1024", "AC1027", "AC1032"] {
        let raw = drawing(version);
        assert!(decode_local_dxf(&raw).is_err());
        assert!(inspect_exact_dxf_geometry(&raw, RequireInsunits).is_err());
        assert!(read_exact_dxf_geometry(&raw, RequireInsunits).is_err());
        let evidence = decode_local_dxf_evidence(&raw).unwrap();
        assert_eq!(evidence.original_bytes(), raw.as_slice());
        assert_eq!(evidence.uncertified_text_count(), 1);
        assert_eq!(evidence.legacy_decoded_text_count(), 1);
        assert_eq!(evidence.lossy_text_count(), 1);

        let (geometry, locators) =
            inspect_exact_dxf_source_pages_evidence(&evidence, RequireInsunits, true).unwrap();
        assert_eq!(geometry.curves.len(), 1);
        assert_eq!(locators.rows.len(), 2);
        let rows = &locators.rows;
        assert_eq!(rows[0].source.handle.as_deref(), Some("B0"));
        assert_eq!(rows[0].display_text.as_deref(), Some("建筑"));
        let legacy = rows[0].text_encoding.as_ref().unwrap();
        assert_eq!(legacy.status, "legacy_decoded");
        assert!(!legacy.uncertified);
        assert_eq!(rows[1].source.handle.as_deref(), Some("B1"));
        let lossy = rows[1].text_encoding.as_ref().unwrap();
        assert_eq!(lossy.status, "lossy_replacement");
        assert!(lossy.uncertified);
        assert!(rows[1]
            .display_text
            .as_deref()
            .unwrap()
            .contains('\u{fffd}'));
        for (i, row) in rows.iter().enumerate() {
            // Reference actual one-based raw value line, not a re-encoded text
            // byte offset or guessed ordinal.
            let proof = &row.text_encoding.as_ref().unwrap().invalid_value_lines;
            assert_eq!(proof.len(), 1);
            let line = proof[0];
            let source = raw.split(|b| *b == b'\n').nth(line - 1).unwrap();
            let expected = if i == 0 {
                &[0xbd, 0xa8, 0xd6, 0xfe][..]
            } else {
                &[0x81, 0x20, 0xff][..]
            };
            assert_eq!(source.strip_suffix(b"\r").unwrap(), expected);
        }
    }
}

#[test]
fn non_text_invalid_utf8_never_becomes_geometry_evidence() {
    for (needle, offset) in [
        (b"10\r\n1\r\n20".as_slice(), 4),
        (b"0\r\nLINE\r\n".as_slice(), 3),
    ] {
        let mut raw = drawing("AC1032");
        let pos = raw.windows(needle.len()).position(|w| w == needle).unwrap();
        raw[pos + offset] = 0xff;
        assert!(decode_local_dxf_evidence(&raw).is_err());
    }
}
