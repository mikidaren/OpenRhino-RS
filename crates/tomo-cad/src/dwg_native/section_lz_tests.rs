use super::*;

fn normal(bytes: &[u8], plain: &[u8]) {
    assert_eq!(decompress_ac18_segment(bytes, plain.len()).unwrap(), plain);
}

#[test]
fn section_lz_literal_and_normal_writer_footer() {
    normal(b"\x01CAD!\x11", b"CAD!");
    normal(b"\x01CAD!\x11\x00\x00", b"CAD!");
    normal(b"\x11\x00\x00", b"");
    let spec_plain = b"ABCDEFGHIJKLMNOPQRST";
    let mut spec = b"\x00\x02".to_vec();
    spec.extend_from_slice(spec_plain);
    spec.push(0x11);
    normal(&spec, spec_plain);
    let nibble_limit = b"\x0fABCDEFGHIJKLMNOPQR\x11";
    normal(nibble_limit, b"ABCDEFGHIJKLMNOPQR");
}

#[test]
fn section_lz_short_overlap_inline_and_downstream_literal_run() {
    // Distance 1, length 6, then two inline bytes. The leading CAD/ data
    // and fully spelled expected plaintext are independent of any encoder.
    normal(b"\x01CAD/\x72\x00AB\x11", b"CAD///////AB");
    // Distance 4 and then a separate four-byte literal-length run.
    normal(b"\x01abcd\x4c\x00\x01CAD!\x11", b"abcdabcCAD!");
    // Two match instructions with no intervening literals.
    normal(b"\x01abcd\x4c\x00\x4c\x00\x11", b"abcdabcdab");
}

#[test]
fn section_lz_medium_and_extended_match_counts() {
    normal(b"\x01ABCD\x23\x0c\x00\x11", b"ABCDABCDA");
    let bytes = b"\x01ABCD\x20\x00\x02\x0c\x00\x11";
    let expected: Vec<_> = b"ABCD".iter().copied().cycle().take(294).collect();
    normal(bytes, &expected);
}

#[test]
fn section_lz_both_high_distance_banks_and_long_literals() {
    for (offset, match_op) in [(0x4000, 0x12), (0x8000, 0x1a)] {
        // Authored large but ordinary literal pages validate the far distances.
        // Put a distinguishable pattern at their start, not a repeat of the tail.
        let mut plain = b"DWG-layer/blue".to_vec();
        plain.resize(offset, b' ');
        let mut bytes = vec![0];
        let encoded = offset - 18;
        bytes.extend(std::iter::repeat_n(0, (encoded - 1) / 255));
        bytes.push(((encoded - 1) % 255 + 1) as u8);
        bytes.extend_from_slice(&plain);
        bytes.extend_from_slice(&[match_op, 0, 0, 0x11]);
        plain.extend_from_slice(b"DWG-");
        normal(&bytes, &plain);
    }
}

#[test]
fn section_lz_long_far_match() {
    let offset = 0x4000;
    let mut bytes = vec![0];
    let encoded = offset - 18;
    bytes.extend(std::iter::repeat_n(0, (encoded - 1) / 255));
    bytes.push(((encoded - 1) % 255 + 1) as u8);
    let mut plain: Vec<_> = b"layer WALL".iter().copied().cycle().take(offset).collect();
    bytes.extend_from_slice(&plain);
    bytes.extend_from_slice(&[0x10, 4, 0, 0, 0x11]);
    plain.extend_from_within(..13);
    normal(&bytes, &plain);
}

#[test]
fn section_lz_rejects_missing_input_and_wrong_declared_size() {
    let stream = b"\x01ABCD\x23\x0c\x00\x11";
    for count in 0..stream.len() {
        assert!(matches!(
            decompress_ac18_segment(&stream[..count], 9),
            Err(SectionLzError::Truncated { .. })
        ));
    }
    assert!(matches!(
        decompress_ac18_segment(stream, 8),
        Err(SectionLzError::ExcessOutput { .. })
    ));
    assert_eq!(
        decompress_ac18_segment(stream, 10),
        Err(SectionLzError::OutputSize {
            expected: 10,
            actual: 9
        })
    );
    assert!(matches!(
        decompress_ac18_segment(b"\x01CAD!\x11\x00", 4),
        Err(SectionLzError::TrailingData { .. })
    ));
    assert!(matches!(
        decompress_ac18_segment(b"\x01CAD!\x11\x00\x00\x00", 4),
        Err(SectionLzError::TrailingData { .. })
    ));
    assert_eq!(
        decompress_ac18_segment(b"\x11", MAX_OUTPUT + 1),
        Err(SectionLzError::OutputLimit)
    );
}

#[test]
fn section_lz_never_reads_external_dictionary() {
    assert_eq!(
        decompress_ac18_segment(b"\x40\x00\x11", 3),
        Err(SectionLzError::InvalidDistance {
            offset: 0,
            distance: 1
        })
    );
}

#[test]
fn section_lz_append_matches_standalone_and_rolls_back_both_dialects() {
    let ac18 = b"\x01CAD/\x72\x00AB\x11";
    let ac21 = b"\x20\0\0\x01A\x30\x02CB";
    let combos = [
        (
            &ac18[..],
            12,
            append_ac18_page as fn(&[u8], usize, usize, &mut Vec<u8>) -> Result<()>,
            decompress_ac18_segment as fn(&[u8], usize) -> Result<Vec<u8>>,
        ),
        (&ac21[..], 6, append_ac21_page, decompress_ac21_segment),
    ];
    for (packed, n, append, fresh) in combos {
        let mut out = Vec::with_capacity(32);
        out.extend_from_slice(b"preceding page");
        let cap = out.capacity();
        let before = out.clone();
        let expected = [before.as_slice(), fresh(packed, n).unwrap().as_slice()].concat();
        append(packed, n, 32, &mut out).unwrap();
        assert_eq!(out, expected);
        assert_eq!(out.capacity(), cap);
        out.truncate(before.len());
        // Full valid payload with a length claim one too long: all output is
        // actually written before the final typed check; no prefix or length leaks.
        let too_long = append(packed, n + 1, 32, &mut out).unwrap_err();
        assert_eq!(
            too_long,
            SectionLzError::OutputSize {
                expected: n + 1,
                actual: n
            }
        );
        assert_eq!(out, before);
        assert!(matches!(
            append(&packed[..packed.len() - 1], n, 32, &mut out),
            Err(SectionLzError::Truncated { .. })
        ));
        assert_eq!(out, before);
        assert_eq!(out.capacity(), cap);
    }
}

#[test]
fn section_lz_append_requires_capacity_and_caps() {
    let ac18 = b"\x01CAD!\x11";
    let ac21 = b"\x00ABCDEFGH";
    for (packed, expected, append) in [
        (
            &ac18[..],
            4,
            append_ac18_page as fn(&[u8], usize, usize, &mut Vec<u8>) -> Result<()>,
        ),
        (&ac21[..], 8, append_ac21_page),
    ] {
        let mut no_capacity = Vec::new();
        assert_eq!(
            append(packed, expected, expected, &mut no_capacity),
            Err(SectionLzError::Allocation)
        );
        assert!(no_capacity.is_empty());
        let mut out = Vec::with_capacity(32);
        out.extend_from_slice(b"old");
        assert_eq!(
            append(packed, expected, expected + 2, &mut out),
            Err(SectionLzError::OutputLimit)
        );
        assert_eq!(
            append(packed, expected, MAX_SECTION + 1, &mut out),
            Err(SectionLzError::OutputLimit)
        );
        assert_eq!(
            append(packed, MAX_OUTPUT + 1, MAX_SECTION, &mut out),
            Err(SectionLzError::OutputLimit)
        );
        assert_eq!(out, b"old");
    }
}

#[test]
fn section_lz_append_never_uses_a_preceding_page_as_dictionary() {
    let mut out = Vec::with_capacity(32);
    out.extend_from_slice(b"preceding page");
    let before = out.clone();
    let ac18 = b"\x40\0\x11"; // distance one before any local data.
    let ac21 = b"\x20\0\0\x01A\x31\0"; // distance two after one local byte.
    assert_eq!(
        append_ac18_page(ac18, 3, 32, &mut out),
        Err(SectionLzError::InvalidDistance {
            offset: 0,
            distance: 1
        })
    );
    assert_eq!(out, before);
    assert_eq!(
        append_ac21_page(ac21, 4, 32, &mut out),
        Err(SectionLzError::InvalidDistance {
            offset: 5,
            distance: 2
        })
    );
    assert_eq!(out, before);
}
