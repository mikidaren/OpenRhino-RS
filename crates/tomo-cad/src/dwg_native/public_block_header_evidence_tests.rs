//! Independently authored clear record-identity fixtures. BLOCK_HEADER,
//! CONTROL, BLOCK, ENDBLK and member fixtures prove only framing/type/ID,
//! deliberately do not claim to contain valid native semantic payloads.
use super::*;

fn fixture_crc(bytes: &[u8]) -> u16 {
    let mut feedback = 0xc0c1u16;
    for &byte in bytes {
        for bit in 0..8 {
            let carry = (feedback & 1) ^ u16::from((byte >> bit) & 1);
            feedback >>= 1;
            if carry != 0 {
                feedback ^= 0xa001;
            }
        }
    }
    feedback
}
#[derive(Default)]
struct BitFixture(Vec<u8>);
impl BitFixture {
    fn bit(&mut self, n: usize, v: u64) {
        self.0.extend((0..n).rev().map(|i| ((v >> i) & 1) as u8));
    }
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.bit(8, x as u64);
        }
    }
    fn bs(&mut self, x: u16) {
        match x {
            0 => self.bit(2, 2),
            256 => self.bit(2, 3),
            1..=255 => {
                self.bit(2, 1);
                self.bit(8, x as u64);
            }
            _ => {
                self.bit(2, 0);
                self.bytes(&x.to_le_bytes());
            }
        }
    }
    fn h(&mut self, code: u8, id: u8) {
        self.bit(8, u64::from((code << 4) + u8::from(id != 0)));
        if id != 0 {
            self.bit(8, u64::from(id));
        }
    }
    fn identity(kind: u8, id: u8) -> Self {
        let mut w = Self::default();
        w.bit(2, 0);
        w.bit(8, u64::from(kind));
        w.h(0, id);
        w
    }
    fn finish(mut self, split: usize) -> Vec<u8> {
        while self.0.len() % 8 != 0 {
            self.0.push(0);
        }
        let mut out = ((self.0.len() / 8) as u16).to_le_bytes().to_vec();
        let tail = (self.0.len() - split) as u8;
        assert!(tail < 128);
        out.push(tail);
        out.extend(self.0.chunks(8).map(|a| a.iter().fold(0, |p, d| p * 2 + d)));
        out.extend(fixture_crc(&out).to_le_bytes());
        out
    }
}
fn identity(t: u8, h: u8) -> Vec<u8> {
    let w = BitFixture::identity(t, h);
    let split = w.0.len();
    w.finish(split)
}
fn layer_record(version: DwgVersion) -> Vec<u8> {
    let mut w = BitFixture::identity(51, 16);
    w.bs(0);
    w.bs(0);
    w.bit(1, 1);
    if version != DwgVersion::R2010 {
        w.bit(1, 0);
    }
    w.bs(0);
    w.bs(1008);
    w.bs(7);
    w.bit(2, 0);
    w.bytes(&0xc3000007u32.to_le_bytes());
    w.bit(8, 0);
    let start = w.0.len();
    w.bs(2);
    for ch in "结构".encode_utf16() {
        w.bytes(&ch.to_le_bytes());
    }
    w.bytes(&((w.0.len() - start) as u16).to_le_bytes());
    w.bit(1, 1);
    let split = w.0.len();
    for (code, id) in [(4, 2), (5, 0), (5, 15), (5, 29), (5, 22)] {
        w.h(code, id);
    }
    w.finish(split)
}
fn hex(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks_exact(2)
        .map(|v| u8::from_str_radix(std::str::from_utf8(v).unwrap(), 16).unwrap())
        .collect()
}
const ROOT18:&str="3f002001c050255a00008740000000000000440000000000000023010000000000003c2ff0000000000000040c0000000000004100000000000000e03fa451105130b0d3";
const NEST1:&str="31003401c050615a000087400000000000004400000000000000230180000000000000300000000000000e03fa44130511051310d4b6";
const NEST2: &str =
    "29003401c050a15a0000874000000000000044000000000000002301c000000000000e03fa44130511051310af14";
const BACK: &str =
    "29003401c050e15a0000874000000000000044000000000000002301c000000000000e03fa44131511051300683f";
const ROOT10:&str="3f002101c050257400010e8000000000000088000000000000004602000000000000785fe000000000000008180000000000008200000000000001c07f48a220a260edcb";
const SOURCE: u64 = 77;
type Bytes = Vec<(u64, Vec<u8>)>;
fn sources(data: &Bytes) -> Vec<SourcedPlainBlockRecord<'_>> {
    data.iter()
        .map(|(h, b)| SourcedPlainBlockRecord {
            source_id: SOURCE,
            record: PlainDwgRecord {
                handle: *h,
                bytes: b,
            },
        })
        .collect()
}
fn header(h: u8, b: u8, name: &str, owned: Vec<u64>, backlinks: Vec<u64>) -> SuppliedBlockHeader {
    SuppliedBlockHeader {
        source_id: SOURCE,
        field_evidence_id: 100 + u64::from(h),
        profile: SuppliedBlockProfile::StaticLocal,
        definition: StaticBlockDefinition {
            handle: h.into(),
            name: name.into(),
            base_point: [3., -1., 0.],
        },
        block_control: 1,
        block_begin: b.into(),
        block_end: u64::from(b) + 1,
        ordered_members: owned,
        insert_backlinks: backlinks,
        block_local_units: Some(4),
    }
}
fn fixture(v: DwgVersion) -> (Vec<SuppliedBlockHeader>, Bytes) {
    let mut h = vec![header(
        0x30,
        0x50,
        "A",
        if v == DwgVersion::R2010 {
            vec![0x60]
        } else {
            vec![0x41, 0x60, 0x42]
        },
        vec![0x40],
    )];
    let mut b = vec![
        (1, identity(48, 1)),
        (0x30, identity(49, 0x30)),
        (0x50, identity(4, 0x50)),
        (0x51, identity(5, 0x51)),
        (0x60, identity(19, 0x60)),
        (16, layer_record(v)),
        (
            0x40,
            hex(if v == DwgVersion::R2010 {
                ROOT10
            } else {
                ROOT18
            }),
        ),
    ];
    if v != DwgVersion::R2010 {
        h.push(header(0x31, 0x52, "B", vec![], vec![0x41, 0x42]));
        b.extend([
            (0x31, identity(49, 0x31)),
            (0x52, identity(4, 0x52)),
            (0x53, identity(5, 0x53)),
            (0x41, hex(NEST1)),
            (0x42, hex(NEST2)),
        ]);
    }
    (h, b)
}
fn strict(
    v: DwgVersion,
    h: &[SuppliedBlockHeader],
    b: &Bytes,
) -> R<SuppliedBlockMetadataInventory> {
    reconcile_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        h,
        &sources(b),
    )
}
fn inspect(
    v: DwgVersion,
    h: &[SuppliedBlockHeader],
    b: &Bytes,
) -> R<SuppliedBlockMetadataInventory> {
    inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        h,
        &sources(b),
    )
}
#[test]
fn supplied_headers_verify_identity_and_actual_nested_reference_graph_but_not_header_payload() {
    for version in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let (mut h, mut b) = fixture(version);
        let a = strict(version, &h, &b).unwrap();
        assert!(a.is_supplied_reference_subgraph_reconciled());
        assert_eq!(a.receipts.len(), b.len());
        assert_eq!(a.supplied_headers[&0x30], h[0]);
        let role = |id| a.receipts.iter().find(|r| r.handle == id).unwrap().role;
        assert_eq!(role(0x30), BlockRecordRole::SuppliedHeaderIdentity);
        assert_eq!(role(0x60), BlockRecordRole::SuppliedMemberIdentityOnly);
        assert_eq!(role(0x50), BlockRecordRole::BoundaryIdentityOnly);
        assert_eq!(role(16), BlockRecordRole::ValidatedLayerIdentity);
        assert_eq!(role(0x40), BlockRecordRole::DecodedStaticInsert);
        let root = &a.reference_graph.as_ref().unwrap().references[&0x40];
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
        if version != DwgVersion::R2010 {
            let g = a.reference_graph.as_ref().unwrap();
            assert_eq!(g.references[&0x41].owner, Some(0x30));
            assert_eq!(g.references[&0x41].block_header, 0x31);
            assert_eq!(g.references[&0x42].block_header, 0x31);
        }
        h.reverse();
        b.reverse();
        assert_eq!(strict(version, &h, &b).unwrap(), a);
    }
}
#[test]
fn supplied_header_mismatched_evidence_and_dependencies_refuse_atomically() {
    let v = DwgVersion::R2018;
    let (h, b) = fixture(v);
    for admission in [LogicalAdmission::Protected, LogicalAdmission::Unverified] {
        assert!(matches!(
            inspect_supplied_block_metadata(admission, v, SOURCE, &h, &sources(&b)),
            Err(Uns(_))
        ));
    }
    let mut foreign = sources(&b);
    foreign[0].source_id = 123;
    assert!(matches!(
        inspect_supplied_block_metadata(
            LogicalAdmission::VerifiedUnprotected,
            v,
            SOURCE,
            &h,
            &foreign
        ),
        Err(Bad(_))
    ));
    let mut bad = h.clone();
    bad[1].field_evidence_id = bad[0].field_evidence_id;
    assert!(matches!(strict(v, &bad, &b), Err(Bad(_))));
    let mut bad = h.clone();
    bad[0].ordered_members.push(0x41);
    assert!(matches!(strict(v, &bad, &b), Err(Bad(_))));
    let mut bad = h.clone();
    bad[0].ordered_members.retain(|x| *x != 0x41);
    assert!(matches!(strict(v, &bad, &b), Err(Bad(_))));
    let mut bad = h.clone();
    bad[1].insert_backlinks.pop();
    assert!(matches!(strict(v, &bad, &b), Err(Bad(_))));
    let mut bad = h.clone();
    bad[1].block_begin = 0x50;
    assert!(matches!(strict(v, &bad, &b), Err(Bad(_))));
    let mut bad = b.clone();
    bad.retain(|(id, _)| *id != 0x60);
    assert!(matches!(inspect(v, &h, &bad), Err(Bad(_))));
    let mut bad = b.clone();
    bad.iter_mut().find(|(x, _)| *x == 0x30).unwrap().1 = identity(51, 0x30);
    assert!(matches!(inspect(v, &h, &bad), Err(Bad(_))));
    let mut bad = b.clone();
    let bytes = &mut bad[1].1;
    *bytes.last_mut().unwrap() ^= 1;
    assert!(matches!(
        inspect(v, &h, &bad),
        Err(DwgNativeError::Checksum(_))
    ));
}
#[test]
fn supplied_header_unsupported_scope_preserves_count_and_never_publishes_graph() {
    let v = DwgVersion::R2013;
    let (h, b) = fixture(v);
    let mut bad = h.clone();
    bad[1].profile = SuppliedBlockProfile::ExternalOrDependent;
    let inv = inspect(v, &bad, &b).unwrap();
    assert_eq!(inv.receipts.len(), b.len());
    assert!(inv.reference_graph.is_none());
    assert!(inv
        .receipts
        .iter()
        .any(|r| r.handle == 0x31 && r.role == BlockRecordRole::Excluded));
    assert!(matches!(strict(v, &bad, &b), Err(Uns(_))));
    let mut additional = b.clone();
    additional.push((0x61, identity(0x70, 0x61)));
    let inv = inspect(v, &h, &additional).unwrap();
    assert_eq!(inv.receipts.len(), additional.len());
    assert!(inv.reference_graph.is_none());
    assert!(inv
        .receipts
        .iter()
        .any(|r| r.handle == 0x61 && r.exclusion.is_some()));
    let mut member = h.clone();
    member[0].ordered_members.push(0x61);
    assert!(inspect(v, &member, &additional)
        .unwrap()
        .reference_graph
        .is_none());
    assert!(strict(v, &member, &additional).is_err());
    // An unrelated unsupported record cannot turn a known contradiction into
    // a successful diagnostic. The actually decoded INSERT still needs its owner.
    let mut bad = h.clone();
    bad[0].ordered_members.retain(|id| *id != 0x41);
    assert!(matches!(inspect(v, &bad, &additional), Err(Bad(_))));
    let mut missing_layer = additional.clone();
    missing_layer.retain(|(id, _)| *id != 16);
    assert!(matches!(inspect(v, &h, &missing_layer), Err(Bad(_))));
}
#[test]
fn supplied_header_backlinks_do_not_make_a_cycle_eligible() {
    let v = DwgVersion::R2018;
    let (mut h, mut b) = fixture(v);
    h[1].ordered_members.push(0x43);
    h[0].insert_backlinks.push(0x43);
    b.push((0x43, hex(BACK)));
    assert!(matches!(
        strict(v, &h, &b),
        Err(Bad("cyclic nested INSERT definitions"))
    ));
    // A separate unknown record is an ordinary diagnostic exclusion, not
    // permission to overlook a cycle of eligible native INSERT payloads.
    b.push((0x61, identity(0x70, 0x61)));
    assert!(matches!(
        inspect(v, &h, &b),
        Err(Bad("cyclic nested INSERT definitions"))
    ));
    assert!(matches!(
        strict(v, &h, &b),
        Err(Bad("cyclic nested INSERT definitions"))
    ));
}
