use super::super::{class, class_in, crc32, read_native_3dm, BrepV2Error, ClassSite, Read};
use super::*;

const BUDGET: usize = 65_536;
const ANON: u32 = 0x4000_8000;
const CLASS_ID: [u8; 16] = [9; 16];
const TYPE_RECORD: u32 = 0x8200_0071;
const ATTRIBUTES_RECORD: u32 = 0x0200_8072;
const OBJECT_END: u32 = 0x8200_007f;

#[test]
fn wide_crc_is_ieee_and_omits_nested_headers_payloads_and_crcs() {
    let independent = encode_chunk(ANON, BUDGET, |c| c.raw(b"123456789")).unwrap();
    let mut r = Read(independent.as_bytes());
    let c = r.expect(ANON).unwrap();
    assert_eq!(c.crc, Some(0xcbf4_3926)); // Published CRC-32 check vector.
    assert_eq!(c.value, 9 + 4);
    r.done().unwrap();

    let outer = encode_chunk(ANON, BUDGET, |o| {
        o.raw(b"left")?;
        o.short(TYPE_RECORD, 4)?;
        o.child(&independent)?;
        o.long(ANON, |c| c.raw(b"bytes within a second child"))?;
        o.raw(b"right")
    })
    .unwrap();
    let c = Read(outer.as_bytes()).chunk().unwrap();
    c.check(&[b"left", b"right"]).unwrap();
    assert_ne!(c.crc, Some(crc32(&[c.data])));
    let mut d = Read(c.data);
    assert_eq!(d.take(4).unwrap(), b"left");
    assert_eq!(d.expect(TYPE_RECORD).unwrap().value, 4);
    let one = d.expect(ANON).unwrap();
    one.check(&[one.data]).unwrap();
    let two = d.expect(ANON).unwrap();
    two.check(&[two.data]).unwrap();
    assert_eq!(d.0, b"right");
    let mut damaged = outer.into_bytes();
    damaged[WIDE_HEADER] ^= 1;
    let changed = Read(&damaged).chunk().unwrap();
    assert!(changed.check(&[&changed.data[..4], b"right"]).is_err());
}

#[test]
fn error_rolls_back_one_child_and_crc_remains_clean() {
    let bytes = encode_chunk(ANON, 60, |c| {
        c.raw(b"L")?;
        assert!(c.long(ANON, |inner| inner.raw(&[7; 59])).is_err());
        assert!(c
            .long(ANON, |inner| {
                inner.raw(b"partially written")?;
                Err(bad("intentional signed fixture failure"))
            })
            .is_err());
        assert!(c.long(TYPE_RECORD, |_| Ok(())).is_err());
        assert!(c.short(ANON, 0).is_err());
        assert!(c.short(TABLE_END, 0).is_err());
        c.raw(b"R")
    })
    .unwrap();
    let c = Read(bytes.as_bytes()).expect(ANON).unwrap();
    assert_eq!(c.data, b"LR");
    c.check(&[b"LR"]).unwrap();
    assert!(encode_chunk(ANON, MAX_ARCHIVE_BYTES + 1, |_| Ok(())).is_err());
}

fn descend(c: &mut ChunkWriter<'_>, depth: usize) -> R<()> {
    if depth == 0 {
        return c.raw(b"leaf");
    }
    c.long(ANON, |o| descend(o, depth - 1))
}

#[test]
fn nested_budget_applies_to_preframed_children_and_class_envelopes_are_strict() {
    let deepest = encode_chunk(ANON, BUDGET, |x| descend(x, MAX_DEPTH - 1)).unwrap();
    assert!(encode_chunk(ANON, BUDGET, |x| descend(x, MAX_DEPTH)).is_err());
    assert!(encode_chunk(ANON, BUDGET, |x| x.child(&deepest)).is_err());
    assert!(encode_class([0; 16], BUDGET, |_| Ok(())).is_err());
    let written = encode_class(CLASS_ID, BUDGET, |c| c.raw(b"authored")).unwrap();
    let (id, data) = class(Read(written.as_bytes()).expect(CLASS).unwrap()).unwrap();
    assert_eq!(id, CLASS_ID);
    assert_eq!(data.data, b"authored");
    data.check(&[data.data]).unwrap();
}

#[test]
fn class_userdata_rejection_reports_static_scope_without_admitting_data() {
    // Only a framed trailer sentinel, not a claimed valid OpenNURBS UserString.
    let framed = encode_chunk(CLASS, BUDGET, |c| {
        c.long(0x2fffb, |u| u.raw(&CLASS_ID))?;
        c.long(CLASS_DATA, |_| Ok(()))?;
        c.long(0x27ffd, |_| Ok(()))?;
        c.short(0x80027fff, 0)
    })
    .unwrap();
    for (site, message) in [
        (ClassSite::LayerRecord, "class user data (layer record)"),
        (
            ClassSite::ObjectGeometry,
            "class user data (object geometry)",
        ),
        (
            ClassSite::OtherClass,
            "class user data (other native class)",
        ),
    ] {
        let result = class_in(Read(framed.as_bytes()).expect(CLASS).unwrap(), site);
        assert!(
            matches!(result, Err(BrepV2Error::UnsupportedInterchange(ref why)) if why == &format!("native 3DM: {message}"))
        );
    }
    let plain = encode_class(CLASS_ID, BUDGET, |c| c.raw(b"authored")).unwrap();
    for site in [
        ClassSite::LayerRecord,
        ClassSite::ObjectGeometry,
        ClassSite::OtherClass,
    ] {
        let (id, data) = class_in(Read(plain.as_bytes()).expect(CLASS).unwrap(), site).unwrap();
        assert_eq!(id, CLASS_ID);
        assert_eq!(data.data, b"authored");
        data.check(&[data.data]).unwrap();
    }
}

#[test]
fn archive_refuses_wrong_order_records_and_invalid_comments_without_partial_progress() {
    let mut a = ArchiveWriter::new(ArchiveVersion::V7, "TOMO3D", BUDGET).unwrap();
    assert!(a.table(SETTINGS_TABLE, |_| Ok(())).is_err());
    assert!(a.table(PROPERTIES_TABLE, |_| Ok(())).is_err());
    assert!(a
        .table(PROPERTIES_TABLE, |t| t.raw(b"not a record"))
        .is_err());
    assert!(a
        .table(PROPERTIES_TABLE, |t| t.short(OPENNURBS_VERSION, 0))
        .is_err());
    a.table(PROPERTIES_TABLE, |t| {
        t.short(OPENNURBS_VERSION, 2450037360)?;
        assert!(t.short(OPENNURBS_VERSION, 2450037360).is_err());
        Ok(())
    })
    .unwrap();
    assert!(a.table(PROPERTIES_TABLE, |_| Ok(())).is_err());
    assert!(a
        .table(SETTINGS_TABLE, |t| t.long(0x2000_8070, |_| Ok(())))
        .is_err());
    assert!(a.finish().is_err());
    for s in ["contains\0nul", "contains\u{1a}eof"] {
        assert!(ArchiveWriter::new(ArchiveVersion::V8, s, BUDGET).is_err());
    }
}

fn selected_table<'a>(file: &'a [u8], tag: u32) -> Read<'a> {
    let mut r = Read(&file[32..]);
    while !r.0.is_empty() {
        let c = r.chunk().unwrap();
        if c.tag == tag {
            return Read(c.data);
        }
    }
    panic!("fixture table absent");
}

/// This exercises container interoperability using already-authored native
/// fields from public-format synthetic reference fixtures for each revision.
/// It does not claim to encode geometry control nets from a TOMO model.
fn reframe_native_fixture(version: ArchiveVersion, donor: &[u8]) -> Vec<u8> {
    let mut archive = ArchiveWriter::new(
        version,
        "TOMO3D wide-container interoperability test\n",
        BUDGET,
    )
    .unwrap();
    let stamp = selected_table(donor, PROPERTIES_TABLE)
        .expect(OPENNURBS_VERSION)
        .unwrap();
    archive
        .table(PROPERTIES_TABLE, |t| {
            t.short(OPENNURBS_VERSION, stamp.value)
        })
        .unwrap();
    let units = selected_table(donor, SETTINGS_TABLE)
        .expect(UNITS_AND_TOLERANCES)
        .unwrap();
    units.check(&[units.data]).unwrap();
    archive
        .table(SETTINGS_TABLE, |t| {
            t.long(UNITS_AND_TOLERANCES, |p| p.raw(units.data))
        })
        .unwrap();

    let l = selected_table(donor, LAYER_TABLE)
        .expect(0x2000_8050)
        .unwrap();
    l.check(&[]).unwrap();
    let (id, d) = class(Read(l.data).expect(CLASS).unwrap()).unwrap();
    let mut ld = Read(d.data);
    ld.take(1 + 5 * 4 + 4 + 20).unwrap();
    let n = ld.u32().unwrap() as usize;
    ld.take(n * 2 + 1 + 4 + 4 + 8 + 1 + 16 + 16 + 1).unwrap();
    let p = d.data.len() - ld.0.len();
    let nested = ld.expect(ANON).unwrap();
    nested.check(&[nested.data]).unwrap();
    d.check(&[&d.data[..p], ld.0]).unwrap();
    archive
        .table(LAYER_TABLE, |t| {
            t.long(l.tag, |record| {
                record.class(id, |data| {
                    data.raw(&d.data[..p])?;
                    data.long(ANON, |c| c.raw(nested.data))?;
                    data.raw(ld.0)
                })
            })
        })
        .unwrap();

    let mut objects = selected_table(donor, OBJECT_TABLE);
    let (kind, geom, attr) = loop {
        let record = objects.expect(0x2000_8070).unwrap();
        record.check(&[]).unwrap();
        let mut x = Read(record.data);
        let kind = x.expect(TYPE_RECORD).unwrap().value;
        let geom = x.expect(CLASS).unwrap();
        let attr = x.expect(ATTRIBUTES_RECORD).unwrap();
        x.end(OBJECT_END).unwrap();
        if kind == 4 {
            break (kind, geom, attr);
        }
    };
    let (id, g) = class(geom).unwrap();
    g.check(&[g.data]).unwrap();
    attr.check(&[attr.data]).unwrap();
    let geometry = encode_class(id, BUDGET, |d| d.raw(g.data)).unwrap();
    archive
        .table(OBJECT_TABLE, |t| {
            t.long(0x2000_8070, |record| {
                record.short(TYPE_RECORD, kind)?;
                record.child(&geometry)?;
                record.long(ATTRIBUTES_RECORD, |a| a.raw(attr.data))?;
                record.short(OBJECT_END, 0)
            })
        })
        .unwrap();
    archive.finish().unwrap()
}

#[test]
fn v7_and_v8_containers_reopen_a_real_native_curve_and_reject_trailing_or_wrong_eof() {
    let cases = [
        (
            ArchiveVersion::V7,
            include_bytes!("../brep/v2/testdata/stage2_editable_mm.3dm").as_slice(),
        ),
        (
            ArchiveVersion::V8,
            include_bytes!("../brep/v2/testdata/w4_nurbs_native.3dm").as_slice(),
        ),
    ];
    for (version, donor) in cases {
        let source = read_native_3dm(donor).unwrap();
        let bytes = reframe_native_fixture(version, donor);
        assert_eq!(&bytes[..32], &donor[..32]);
        let mut r = Read(&bytes[32..]);
        let start = r.expect(START_COMMENT).unwrap();
        assert!(start.data.ends_with(&[0x1a, 0]));
        let mut sections = vec![];
        loop {
            let c = r.chunk().unwrap();
            if c.tag == EOF {
                assert_eq!(c.value, 8);
                assert_eq!(
                    u64::from_le_bytes(c.data.try_into().unwrap()),
                    bytes.len() as u64
                );
                break;
            }
            sections.push(c.tag);
        }
        r.done().unwrap();
        let mut canonical = TABLES.to_vec();
        canonical.push(HISTORY_TABLE);
        assert_eq!(sections, canonical);
        for tag in EMPTY_COMPAT_TABLES
            .into_iter()
            .chain([MATERIAL_TABLE, GROUP_TABLE, DEFINITION_TABLE, HISTORY_TABLE])
        {
            let framed = selected_table(&bytes, tag);
            assert_eq!(framed.0, &header(TABLE_END, 0));
        }
        selected_table(&bytes, HISTORY_TABLE)
            .end(TABLE_END)
            .unwrap();
        let model = read_native_3dm(&bytes).unwrap();
        assert_eq!(model.version, version.number());
        assert_eq!(model.unit_system, source.unit_system);
        assert_eq!(model.layers, source.layers);
        assert_eq!(model.objects.len(), 1);
        assert!(source.objects.contains(&model.objects[0]));
        let mut broken = bytes.clone();
        let i = broken.len() - 8;
        broken[i] ^= 1;
        assert!(read_native_3dm(&broken).is_err());
        let mut tailed = bytes;
        tailed.push(0);
        assert!(read_native_3dm(&tailed).is_err());
    }
}
