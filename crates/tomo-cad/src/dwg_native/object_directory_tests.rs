//! Independent, synthetic logical-section fixtures only. No DWG container,
//! file header, locator or protected-page encoding is generated.
use super::*;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;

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
        self.0.extend((0..n).rev().map(|i| ((v >> i) & 1) as u8))
    }
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.bit(8, x as u64)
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
    fn bd(&mut self, v: f64) {
        self.bit(2, 0);
        self.rd(v)
    }
    fn rd(&mut self, v: f64) {
        self.bytes(&v.to_le_bytes())
    }
    fn h(&mut self, code: u8, id: u8) {
        self.bit(8, u64::from((code << 4) + u8::from(id != 0)));
        if id != 0 {
            self.bit(8, u64::from(id))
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
            self.0.push(0)
        }
        let mut out = ((self.0.len() / 8) as u16).to_le_bytes().to_vec();
        unsigned(&mut out, (self.0.len() - split) as u64);
        out.extend(self.0.chunks(8).map(|a| a.iter().fold(0, |p, d| p * 2 + d)));
        out.extend(fixture_crc(&out).to_le_bytes());
        out
    }
}
fn layer(v: DwgVersion) -> Vec<u8> {
    let mut w = BitFixture::identity(51, 16);
    w.bs(0);
    w.bs(0);
    w.bit(1, 1);
    if v != DwgVersion::R2010 {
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
        w.bytes(&ch.to_le_bytes())
    }
    w.bytes(&((w.0.len() - start) as u16).to_le_bytes());
    w.bit(1, 1);
    let split = w.0.len();
    for (code, id) in [(4, 2), (5, 0), (5, 15), (5, 29), (5, 22)] {
        w.h(code, id);
    }
    w.finish(split)
}
fn entity(v: DwgVersion, kind: u8, id: u8, owner: u8, radius: f64) -> Vec<u8> {
    let mut w = BitFixture::identity(kind, id);
    w.bs(0);
    w.bit(1, 0);
    w.bit(2, u64::from(owner));
    w.bs(0);
    w.bit(1, 1);
    if v != DwgVersion::R2010 {
        w.bit(1, 0);
    }
    w.bs(256);
    w.bd(1.);
    w.bit(17, 0);
    w.bs(0);
    w.bit(8, 29);
    match kind {
        19 => {
            w.bit(1, 1);
            w.rd(1000.);
            w.bit(2, 3);
            w.rd(3000.);
            w.rd(0.);
            w.bit(2, 0);
            w.bit(2, 3);
        }
        17 | 18 => {
            for x in [0., 1000., 0., radius] {
                w.bd(x);
            }
            w.bit(2, 3);
            if kind == 17 {
                w.bd(0.);
                w.bd(std::f64::consts::FRAC_PI_2);
            }
        }
        0x4d => {
            w.bs(512 | 16 | 8);
            w.bd(100.);
            w.bs(3);
            w.bs(3);
            w.rd(0.);
            w.rd(0.);
            w.bit(2, 3);
            w.rd(2000.);
            w.bit(2, 0);
            w.bit(2, 0);
            w.bit(2, 3);
            w.rd(1000.);
            for b in [-1., 0., 0.] {
                w.bd(b);
            }
        }
        _ => panic!("known fixture type"),
    }
    w.bit(1, 0);
    let split = w.0.len();
    w.h(5, 16);
    w.finish(split)
}
fn unknown(kind: u8, id: u8) -> Vec<u8> {
    let w = BitFixture::identity(kind, id);
    let split = w.0.len();
    w.finish(split)
}
fn unsigned(out: &mut Vec<u8>, mut x: u64) {
    while x >= 128 {
        out.push((x as u8 & 0x7f) | 0x80);
        x >>= 7;
    }
    out.push(x as u8);
}
fn signed(out: &mut Vec<u8>, x: i64) {
    let mut m = x.unsigned_abs();
    while m >= 64 {
        out.push((m as u8 & 0x7f) | 0x80);
        m >>= 7;
    }
    out.push(m as u8 | if x < 0 { 0x40 } else { 0 });
}
fn raw_page(out: &mut Vec<u8>, payload: &[u8]) {
    let mut page = ((2 + payload.len()) as u16).to_be_bytes().to_vec();
    page.extend_from_slice(payload);
    out.extend(&page);
    out.extend(fixture_crc(&page).to_be_bytes());
}
fn page(out: &mut Vec<u8>, rows: &[(u64, usize)]) {
    let mut payload = Vec::new();
    let (mut h, mut p) = (0, 0);
    for &(handle, offset) in rows {
        unsigned(&mut payload, handle - h);
        h = handle;
        signed(&mut payload, offset as i64 - p);
        p = offset as i64;
    }
    raw_page(out, &payload)
}
fn directory(pages: &[&[(u64, usize)]]) -> Vec<u8> {
    let mut out = vec![];
    for p in pages {
        page(&mut out, p);
    }
    page(&mut out, &[]);
    out
}
fn add_section(objects: &mut Vec<u8>, r: Vec<u8>) -> usize {
    let i = objects.len();
    objects.extend(r);
    i
}
fn with<'a>(
    v: DwgVersion,
    h: &'a [u8],
    b: &'a [u8],
    raw: Option<u16>,
) -> PlainLogicalDirectoryInput<'a> {
    PlainLogicalDirectoryInput {
        admission: LogicalAdmission::VerifiedUnprotected,
        version: v,
        handles: h,
        objects: b,
        source_insunits: raw,
    }
}
#[test]
fn dwg_logical_directory_three_versions_page_reset_negative_offsets_and_exact_curves() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let mut obj = OBJECTS_PREFIX.to_vec();
        let a = add_section(&mut obj, entity(v, 19, 44, 2, 1.));
        let c = add_section(&mut obj, entity(v, 17, 46, 2, 500.));
        let l = add_section(&mut obj, layer(v));
        let b = add_section(&mut obj, entity(v, 18, 45, 2, 500.));
        let d = add_section(&mut obj, entity(v, 77, 47, 2, 1.));
        let h = directory(&[&[(16, l), (44, a), (45, b)], &[(46, c), (47, d)]]);
        let doc = read_plain_logical_directory(
            with(v, &h, &obj, Some(4)),
            DwgUnitsPolicy::RequireInsunits,
        )
        .unwrap();
        assert_eq!(doc.selected.version, v);
        assert_eq!(doc.source_insunits, Some(4));
        assert_eq!(doc.selected.source_units, DwgUnits::Millimetres);
        assert_eq!(doc.selected.layers[&16].name, "结构");
        use LogicalObjectDisposition::{ExactGeometry, LayerMetadata};
        assert_eq!(
            doc.objects
                .iter()
                .map(|x| (x.handle, x.object_type, x.byte_range.start, x.disposition))
                .collect::<Vec<_>>(),
            [
                (16, 51, l, LayerMetadata),
                (44, 19, a, ExactGeometry),
                (45, 18, b, ExactGeometry),
                (46, 17, c, ExactGeometry),
                (47, 77, d, ExactGeometry)
            ]
        );
        assert_eq!(
            doc.coverage,
            LogicalObjectsCoverage {
                section_bytes: obj.len(),
                preamble_bytes: 4,
                framed_record_bytes: obj.len() - 4,
                unindexed_bytes: 0,
            }
        );
        assert_eq!(
            doc.selected.entities[0].curves,
            [Curve3D::Line {
                start: Vec3::new(1., 0., 0.),
                end: Vec3::new(3., 0., 0.)
            }]
        );
        assert!(
            matches!(&doc.selected.entities[1].curves[..],[Curve3D::Circle{radius,..}] if *radius==0.5)
        );
        assert!(
            matches!(&doc.selected.entities[2].curves[..],[Curve3D::Arc{angles,..}] if angles.max==std::f64::consts::FRAC_PI_2)
        );
        assert_eq!(doc.selected.entities[3].curves.len(), 3);
        assert!(
            matches!(&doc.selected.entities[3].curves[0],Curve3D::Arc{frame,..} if frame.normal.z<0.)
        );
    }
}
#[test]
fn dwg_logical_directory_reports_all_excluded_and_unindexed_spans() {
    let v = DwgVersion::R2018;
    let mut obj = OBJECTS_PREFIX.to_vec();
    let l = add_section(&mut obj, layer(v));
    let early = obj.len();
    obj.extend([0x10, 0x00, 0x88]);
    let good = add_section(&mut obj, entity(v, 19, 44, 2, 1.));
    let paper = add_section(&mut obj, entity(v, 19, 45, 1, 1.));
    let spline = add_section(&mut obj, spline_tests::fit_only(v, 46));
    let insert = add_section(&mut obj, unknown(0x07, 47));
    let unk = add_section(&mut obj, unknown(99, 48));
    let late = obj.len();
    obj.push(0);
    let h = directory(&[
        &[(16, l), (44, good), (45, paper)],
        &[(46, spline), (47, insert), (48, unk)],
    ]);
    let report = inspect_plain_logical_directory(
        with(v, &h, &obj, Some(4)),
        DwgUnitsPolicy::RequireInsunits,
    )
    .unwrap();
    assert_eq!(report.unindexed, [early..good, late..late + 1]);
    assert_eq!(report.selected.entities.len(), 1);
    assert_eq!(report.selected.layers.len(), 1);
    assert!(!report.is_complete());
    assert_eq!(
        report.coverage,
        LogicalObjectsCoverage {
            section_bytes: obj.len(),
            preamble_bytes: 4,
            framed_record_bytes: obj.len() - 8,
            unindexed_bytes: 4,
        }
    );
    use LogicalObjectDisposition::{ExactGeometry, Excluded, LayerMetadata};
    assert_eq!(
        report
            .objects
            .iter()
            .map(|x| (x.handle, x.disposition))
            .collect::<Vec<_>>(),
        [
            (16, LayerMetadata),
            (44, ExactGeometry),
            (45, Excluded),
            (46, Excluded),
            (47, Excluded),
            (48, Excluded),
        ]
    );
    assert_eq!(
        report
            .excluded
            .iter()
            .map(|x| (x.handle, x.object_type, x.byte_range.start))
            .collect::<Vec<_>>(),
        [
            (45, 19, paper),
            (46, 0x24, spline),
            (47, 0x07, insert),
            (48, 99, unk)
        ]
    );
    assert!(report.excluded[0].reason.contains("paper-space"));
    assert!(report.excluded[1].reason.contains("SPLINE"));
    assert!(report.excluded[2].reason.contains("INSERT"));
    assert!(report.excluded[3].reason.contains("unsupported"));
    assert_eq!(
        read_plain_logical_directory(with(v, &h, &obj, Some(4)), DwgUnitsPolicy::RequireInsunits)
            .unwrap_err(),
        LogicalDirectoryError::Incomplete {
            excluded: 4,
            unindexed: 2
        }
    );
}
#[test]
fn dwg_logical_directory_accounting_rejects_same_count_wrong_receipts() {
    let mut receipts = BTreeMap::new();
    note_receipt(&mut receipts, 16, DecodeReceipt::LayerMetadata).unwrap();
    note_receipt(&mut receipts, 44, DecodeReceipt::ExactGeometry(18)).unwrap();
    // Same count as the index, but the mapped native type differs.
    assert_eq!(
        take_receipt(&mut receipts, 44, 19),
        Err(LogicalDirectoryError::DecoderAccounting { handle: 44 })
    );
    assert_eq!(
        take_receipt(&mut receipts, 45, 19),
        Err(LogicalDirectoryError::DecoderAccounting { handle: 45 })
    );
    assert_eq!(
        note_receipt(
            &mut receipts,
            16,
            DecodeReceipt::Excluded {
                kind: 51,
                reason: "excluded layer",
                related_layer_handle: None,
            }
        ),
        Err(LogicalDirectoryError::DecoderAccounting { handle: 16 })
    );
}
#[test]
fn dwg_logical_directory_units_have_no_implicit_defaults_or_conflicting_overrides() {
    use DwgUnits::*;
    let v = DwgVersion::R2010;
    let mut obj = OBJECTS_PREFIX.to_vec();
    let p = add_section(&mut obj, layer(v));
    let h = directory(&[&[(16, p)]]);
    let read = |raw, pol| read_plain_logical_directory(with(v, &h, &obj, raw), pol);
    for (num, expected) in [(1, Inches), (2, Feet), (4, Millimetres), (6, Metres)] {
        assert_eq!(
            read(Some(num), DwgUnitsPolicy::RequireInsunits)
                .unwrap()
                .selected
                .source_units,
            expected
        );
        assert_eq!(
            read(Some(num), DwgUnitsPolicy::Explicit(expected))
                .unwrap()
                .source_insunits,
            Some(num)
        );
    }
    for raw in [None, Some(0)] {
        assert_eq!(
            read(raw, DwgUnitsPolicy::RequireInsunits).unwrap_err(),
            LogicalDirectoryError::UnitsRequired
        );
        assert_eq!(
            read(raw, DwgUnitsPolicy::Explicit(Feet))
                .unwrap()
                .selected
                .source_units,
            Feet
        );
    }
    assert_eq!(
        read(Some(4), DwgUnitsPolicy::Explicit(Metres)).unwrap_err(),
        LogicalDirectoryError::ConflictingInsunits {
            declared: 4,
            explicit: Metres
        }
    );
    assert_eq!(
        read(Some(21), DwgUnitsPolicy::Explicit(Feet)).unwrap_err(),
        LogicalDirectoryError::UnsupportedInsunits(21)
    );
}
#[test]
fn dwg_logical_directory_protection_and_whole_file_are_refused_before_decoding() {
    let v = DwgVersion::R2010;
    for (admission, err) in [
        (
            LogicalAdmission::Protected,
            LogicalDirectoryError::ProtectedInput,
        ),
        (
            LogicalAdmission::Unverified,
            LogicalDirectoryError::UnverifiedInput,
        ),
    ] {
        let input = PlainLogicalDirectoryInput {
            admission,
            ..with(v, b"AC1024", b"AC1024", None)
        };
        assert_eq!(
            inspect_plain_logical_directory(input, DwgUnitsPolicy::RequireInsunits).unwrap_err(),
            err
        );
    }
    for (h, o) in [
        (b"AC1024".as_slice(), b"".as_slice()),
        (b"".as_slice(), b"AC1004".as_slice()),
    ] {
        assert_eq!(
            inspect_plain_logical_directory(with(v, h, o, None), DwgUnitsPolicy::RequireInsunits)
                .unwrap_err(),
            LogicalDirectoryError::WholeFileNotSupported
        );
    }
}
#[test]
fn dwg_logical_directory_structural_errors_are_atomic_in_both_modes() {
    let v = DwgVersion::R2013;
    let mut obj = OBJECTS_PREFIX.to_vec();
    let l = add_section(&mut obj, layer(v));
    let line = add_section(&mut obj, entity(v, 19, 44, 2, 1.));
    let good = directory(&[&[(16, l), (44, line)]]);
    let inspect = |h: &[u8], o: &[u8]| {
        inspect_plain_logical_directory(with(v, h, o, Some(4)), DwgUnitsPolicy::RequireInsunits)
    };
    let invalid = |h: &[u8], o: &[u8]| {
        assert!(inspect(h, o).is_err());
        assert!(read_plain_logical_directory(
            with(v, h, o, Some(4)),
            DwgUnitsPolicy::RequireInsunits
        )
        .is_err());
    };
    let mut corrupt = good.clone();
    corrupt[2] ^= 1;
    assert_eq!(
        inspect(&corrupt, &obj).unwrap_err(),
        LogicalDirectoryError::MapChecksum { page: 0 }
    );
    invalid(&good[..good.len() - 1], &obj); // Truncated terminator CRC.
    invalid(&good[..good.len() - 4], &obj); // Missing terminator.
    corrupt = good.clone();
    corrupt.push(0);
    invalid(&corrupt, &obj);
    let same_handle = directory(&[&[(16, l)], &[(16, line)]]);
    invalid(&same_handle, &obj);
    let alias = directory(&[&[(16, l), (44, l)]]);
    assert_eq!(
        inspect(&alias, &obj).unwrap_err(),
        Bad("overlapping or aliased DWG object records")
    );
    let wrong_handle = directory(&[&[(16, l), (43, line)]]);
    invalid(&wrong_handle, &obj);
    let bounds = directory(&[&[(16, l), (44, obj.len())]]);
    invalid(&bounds, &obj);
    let missing_layer = directory(&[&[(44, line)]]);
    invalid(&missing_layer, &obj);
    let mut late = obj.clone();
    *late.last_mut().unwrap() ^= 1;
    invalid(&good, &late);
    let bad_radius = add_section(&mut obj, entity(v, 18, 45, 2, 0.));
    let h = directory(&[&[(16, l), (44, line), (45, bad_radius)]]);
    invalid(&h, &obj);
    let late_unsupported = add_section(&mut obj, unknown(0x24, 46));
    let h = directory(&[&[(16, l), (44, line), (46, late_unsupported)]]);
    *obj.last_mut().unwrap() ^= 1;
    invalid(&h, &obj); // Unknown payload is still CRC-checked.
}
#[test]
fn dwg_logical_directory_map_modular_and_resource_limits() {
    // Literal empty-page CRC, independent from our page-fixture writer.
    assert!(map_rows(&[0, 2, 1, 0xd0], 0).unwrap().is_empty());
    let terminate = |payload: &[u8]| {
        let mut h = vec![];
        raw_page(&mut h, payload);
        raw_page(&mut h, &[]);
        h
    };
    for payload in [
        &[1, 0x41][..],    // signed negative address underflows at section origin.
        &[1, 0x80, 0][..], // overlong zero offset.
        &[1, 0x40][..],    // negative zero.
        &[0x81, 0, 1][..], // overlong handle.
        &[1, 0x80][..],    // incomplete offset.
        &[0, 1][..],       // duplicate / null handle delta.
    ] {
        assert!(map_rows(&terminate(payload), 128).is_err());
    }
    let mut payload = vec![];
    unsigned(&mut payload, u64::MAX);
    signed(&mut payload, 0);
    unsigned(&mut payload, 1);
    signed(&mut payload, 1);
    assert!(map_rows(&terminate(&payload), 128).is_err()); // UMC accumulator wrap.
    let giant = terminate(&vec![1; MAX_HANDLE_PAGE]);
    assert!(map_rows(&giant, 128).is_err());
    let too_big = vec![0; MAX_HANDLES_BYTES + 1];
    assert_eq!(
        inspect_plain_logical_directory(
            with(DwgVersion::R2018, &too_big, &[], Some(6)),
            DwgUnitsPolicy::RequireInsunits
        )
        .unwrap_err(),
        ResourceLimit
    );
}

#[path = "spline_tests.rs"]
mod spline_tests;
#[test]
fn dwg_logical_directory_unsupported_layer_and_its_dependents_are_inventory_only() {
    for v in [DwgVersion::R2013, DwgVersion::R2018] {
        let mut obj = OBJECTS_PREFIX.to_vec();
        let mut unsupported = BitFixture::identity(51, 16);
        unsupported.bs(0);
        unsupported.bs(0);
        unsupported.bit(1, 1);
        unsupported.bit(1, 1); // Layer has a data store outside the decoder profile.
        let split = unsupported.0.len();
        let l = add_section(&mut obj, unsupported.finish(split));
        let a = add_section(&mut obj, entity(v, 19, 44, 2, 1.));
        let h = directory(&[&[(16, l), (44, a)]]);
        let input = || with(v, &h, &obj, Some(6));
        let report =
            inspect_plain_logical_directory(input(), DwgUnitsPolicy::RequireInsunits).unwrap();
        assert!(report.selected.layers.is_empty() && report.selected.entities.is_empty());
        assert!(report.unindexed.is_empty());
        assert_eq!(
            report
                .excluded
                .iter()
                .map(|e| (e.handle, e.object_type, e.byte_range.start))
                .collect::<Vec<_>>(),
            [(16, 51, l), (44, 19, a)]
        );
        assert!(report.excluded[0].reason.contains("layer data store"));
        assert!(report.excluded[1].reason.contains("layer"));
        assert_eq!(report.excluded[1].related_layer_handle, Some(16));
        assert_eq!(
            read_plain_logical_directory(input(), DwgUnitsPolicy::RequireInsunits).unwrap_err(),
            LogicalDirectoryError::Incomplete {
                excluded: 2,
                unindexed: 0,
            }
        );
    }
}

#[test]
fn dwg_logical_directory_large_offsets_have_platform_uniform_resource_error() {
    for delta in [
        (MAX_OBJECT_BYTES as i64) + 1,
        -((MAX_OBJECT_BYTES as i64) + 1),
        1i64 << 40,
        -(1i64 << 40),
    ] {
        let mut row = vec![];
        unsigned(&mut row, 1);
        signed(&mut row, delta);
        let mut map = vec![];
        raw_page(&mut map, &row);
        raw_page(&mut map, &[]);
        assert_eq!(
            map_rows(&map, 128),
            Err(LogicalDirectoryError::ResourceLimit)
        );
    }
}
