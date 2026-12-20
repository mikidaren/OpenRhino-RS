use super::*;

fn decode(bytes: &[u8], expected: &[u8]) {
    assert_eq!(
        decompress_ac21_segment(bytes, expected.len()).unwrap(),
        expected
    );
}

#[test]
fn section_lz_ac21_short_literals_and_every_tail_is_a_permutation() {
    for (packed, plain) in [
        (&b"\x20\0\0\x01A"[..], &b"A"[..]),
        (b"\x20\0\0\x02BA", b"AB"),
        (b"\x20\0\0\x03CBA", b"ABC"),
        (b"\x20\0\0\x05BCDEA", b"ABCDE"),
    ] {
        decode(packed, plain);
    }
    let input: Vec<_> = (0u8..32).collect();
    for len in 0..=32 {
        let mut out = Vec::new();
        reorder_literals(
            |block| {
                out.extend_from_slice(block);
                Ok(())
            },
            &input[..len],
        )
        .unwrap();
        out.sort_unstable();
        assert_eq!(out, &input[..len]);
    }
}

#[test]
fn section_lz_ac21_applies_8_16_32_and_remainder_order() {
    decode(b"\x00ABCDEFGH", b"ABCDEFGH");
    decode(b"\x08IJKLMNOPABCDEFGH", b"ABCDEFGHIJKLMNOP");
    decode(
        b"\x0f\x0bYZabcdefQRSTUVWXIJKLMNOPABCDEFGHih",
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefhi",
    );
}

#[test]
fn section_lz_ac21_overlap_inline_and_literal_continuation() {
    // Case 3: repeat one byte, then consume two reordered inline literals.
    decode(b"\x20\0\0\x01A\x30\x02CB", b"AAAABC");
    // Case 1: repeat starting four bytes, then read the next normal literal opcode.
    decode(
        b"\x20\0\0\x04ABCD\x10\x03\x00\x00EFGHIJKL",
        b"ABCDABCEFGHIJKL",
    );
    // A consecutive match (0xf? alias for case 0 after a previous match only).
    decode(b"\x20\0\0\x01A\x30\x00\xf0\x00\x00", &[b'A'; 23]);
}

#[test]
fn section_lz_ac21_long_literals_and_two_byte_distance_forms() {
    let mut input = b"\x20\0\0\x04BIM!".to_vec();
    input.extend_from_slice(&[0x24, 4, 0, 0]); // four copied bytes, distance four.
    decode(&input, b"BIM!BIM!");
    let mut long = b"\x20\0\0\x01A".to_vec();
    long.extend_from_slice(&[0x28, 0, 0, 0, 0]); // 256 copied bytes, distance one.
    decode(&long, &[b'A'; 257]);

    let literal = vec![b'Q'; 283];
    let mut packed = vec![0x0f, 0xff, 5, 0];
    packed.extend_from_slice(&literal);
    decode(&packed, &literal);
}

#[test]
fn section_lz_ac21_rejects_short_stream_claim_and_zero_distance() {
    let valid = b"\x20\0\0\x01A\x30\x02CB";
    assert!(matches!(
        decompress_ac21_segment(&valid[..valid.len() - 1], 6),
        Err(Error::Truncated { .. })
    ));
    assert!(matches!(
        decompress_ac21_segment(valid, 5),
        Err(Error::ExcessOutput { .. })
    ));
    assert_eq!(
        decompress_ac21_segment(valid, 7),
        Err(Error::OutputSize {
            expected: 7,
            actual: 6
        })
    );
    assert_eq!(
        decompress_ac21_segment(valid, MAX_OUTPUT + 1),
        Err(Error::OutputLimit)
    );
    let zero_distance = b"\x20\0\0\x01A\x23\0\0\0";
    assert!(matches!(
        decompress_ac21_segment(zero_distance, 4),
        Err(Error::InvalidDistance { distance: 0, .. })
    ));
}
