use super::*;

// Hand-authored plain INSERT records: modular record framing, native entity
// payload, handle stream and CRC. These are not whole DWG fixtures. The first
// links model space to A(0x30); two nested occurrences link A to B(0x31).
fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks_exact(2)
        .map(|v| u8::from_str_radix(std::str::from_utf8(v).unwrap(), 16).unwrap())
        .collect()
}
fn def(handle: u64, name: &str) -> StaticBlockDefinition {
    StaticBlockDefinition {
        handle,
        name: name.into(),
        base_point: [3., -1., 0.],
    }
}
fn rec(handle: u64, b: &[u8]) -> PlainDwgRecord<'_> {
    PlainDwgRecord { handle, bytes: b }
}
const ROOT18:&str="3f002001c050255a00008740000000000000440000000000000023010000000000003c2ff0000000000000040c0000000000004100000000000000e03fa451105130b0d3";
const NEST1:&str="31003401c050615a000087400000000000004400000000000000230180000000000000300000000000000e03fa44130511051310d4b6";
const NEST2: &str =
    "29003401c050a15a0000874000000000000044000000000000002301c000000000000e03fa44130511051310af14";
const BACK: &str =
    "29003401c050e15a0000874000000000000044000000000000002301c000000000000e03fa44131511051300683f";
const ROOT10:&str="3f002101c050257400010e8000000000000088000000000000004602000000000000785fe000000000000008180000000000008200000000000001c07f48a220a260edcb";

#[test]
fn public_block_graph_keeps_nested_occurrences_and_native_fields() {
    let a = bytes(ROOT18);
    let b = bytes(NEST1);
    let c = bytes(NEST2);
    let defs = [def(0x30, "A"), def(0x31, "B")];
    for v in [DwgVersion::R2013, DwgVersion::R2018] {
        let graph = read_public_block_references(
            LogicalAdmission::VerifiedUnprotected,
            v,
            &defs,
            &[16],
            &[rec(0x42, &c), rec(0x40, &a), rec(0x41, &b)],
        )
        .unwrap();
        assert_eq!(graph.definitions[&0x30].base_point, [3., -1., 0.]);
        assert_eq!(graph.references.len(), 3);
        let root = &graph.references[&0x40];
        assert_eq!(
            (
                root.owner,
                root.block_header,
                root.layer,
                root.insertion,
                root.rotation_radians,
                root.scale
            ),
            (None, 0x30, 16, [2.5, -3., 1.], 0.5, [-1., 2., 4.])
        );
        let one = &graph.references[&0x41];
        let two = &graph.references[&0x42];
        assert_eq!(one.block_header, two.block_header);
        assert_eq!(one.owner, Some(0x30));
        assert_eq!(one.scale, [-2.; 3]);
        assert_eq!(two.scale, [1.; 3]);
    }
    let a = bytes(ROOT10);
    assert_eq!(
        read_public_block_references(
            LogicalAdmission::VerifiedUnprotected,
            DwgVersion::R2010,
            &defs,
            &[16],
            &[rec(0x40, &a)]
        )
        .unwrap()
        .references[&0x40]
            .scale,
        [-1., 2., 4.]
    );
}

#[test]
fn public_block_graph_rejects_late_cycle_missing_refs_and_wrong_credentials() {
    let a = bytes(ROOT18);
    let b = bytes(NEST1);
    let c = bytes(BACK);
    let defs = [def(0x30, "A"), def(0x31, "B")];
    let check = |records: &[PlainDwgRecord], defs: &[StaticBlockDefinition], layers: &[u64]| {
        read_public_block_references(
            LogicalAdmission::VerifiedUnprotected,
            DwgVersion::R2018,
            defs,
            layers,
            records,
        )
    };
    assert_eq!(
        check(&[rec(0x40, &a), rec(0x41, &b), rec(0x43, &c)], &defs, &[16]),
        Err(Bad("cyclic nested INSERT definitions"))
    );
    assert_eq!(
        check(&[rec(0x40, &a), rec(0x41, &b)], &defs[..1], &[16]),
        Err(Bad("unresolved INSERT layer or target"))
    );
    assert_eq!(
        check(&[rec(0x40, &a)], &defs, &[]),
        Err(Bad("unresolved INSERT layer or target"))
    );
    assert_eq!(
        check(&[rec(0x41, &b)], &defs[1..], &[16]),
        Err(Bad("unresolved INSERT owner"))
    );
    assert_eq!(
        check(&[rec(0x40, &a), rec(0x40, &a)], &defs, &[16]),
        Err(Bad("duplicate INSERT graph identity"))
    );
    let empty = rec(0, &[]);
    for admission in [LogicalAdmission::Protected, LogicalAdmission::Unverified] {
        assert!(matches!(
            read_public_block_references(
                admission,
                DwgVersion::R2018,
                &defs,
                &[16],
                std::slice::from_ref(&empty)
            ),
            Err(DwgNativeError::Unsupported(_))
        ));
    }
}
