//! Independent, synthetic *clear logical* acceptance, NOT a DWG file fixture.
//! No raw container/page-header discovery, protected bytes, decompression
//! recovery, or private drawing. The fixture's roles/metadata are authored
//! explicitly; only ordinary already-plain record identities/semantics enter
//! the admitted APIs. A scoped subgraph is not decoded BLOCK_HEADER payload.
use tomo_cad::dwg_native::{
    object_directory::{DwgUnitsPolicy, LogicalAdmission, LogicalObjectDisposition},
    public_blocks::{
        header_evidence::{
            inspect_supplied_block_metadata, reconcile_supplied_block_metadata, BlockRecordRole,
            SourcedPlainBlockRecord, SuppliedBlockHeader, SuppliedBlockProfile,
        },
        StaticBlockDefinition,
    },
    public_manifest::{
        inspect_public_logical_manifest, read_public_logical_manifest, PublicLogicalManifest,
        PublicLogicalRole, PublicManifestError, PublicPageOriginClaim, PublicSectionRoleClaim,
        SourcedUnitEvidence,
    },
    public_metadata::{
        ExactMetresScale, PublicMetadataError, PublicUnitEvidence, UnitResolutionOrigin,
    },
    read_plain_dwg_records,
    section_directory::{
        verify_public_dwg_sections, PublicPageRow, PublicSectionAccess, PublicSectionCodec,
        PublicSectionRow,
    },
    DwgNativeError, DwgUnits, DwgVersion, PlainDwgRecord,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;
const SOURCE: u64 = 0x1024_1032;
const HANDLES: u32 = 42;
const OBJECTS: u32 = 77;
const OTHER: u32 = 91;

// Independently authored literals already exercised by the E1 clear logical
// fixture; re-used here in a different manifest/page order to distinguish
// metadata reconciliation from the underlying ordinary record decoder.
const LAYER_10: &[u8] = &[
    0x1e, 0, 0x4e, 0x0c, 0xc0, 0x44, 0x2b, 0x1e, 0, 0x68, 0x38, 0x0e, 0, 1, 0x86, 0, 0x81, 0x4c,
    0xac, 0x20, 0x80, 0x15, 0, 0x50, 0x40, 0x94, 0x14, 0x43, 0xd4, 0x47, 0x54, 0x45, 0x80, 0xdf,
    0xb0,
];
const LAYER_13_18: &[u8] = &[
    0x1e, 0, 0x4d, 0x0c, 0xc0, 0x44, 0x2a, 0x8f, 0, 0x34, 0x1c, 7, 0, 0, 0xc3, 0, 0x40, 0xa6, 0x56,
    0x10, 0x40, 0x0a, 0x80, 0x28, 0x20, 0x4a, 0x0a, 0x21, 0xea, 0x23, 0xaa, 0x22, 0xc0, 0xfc, 0x2d,
];
const LINE_10: &[u8] = &[
    0x2c, 0, 0x17, 4, 0xc0, 0x4b, 0x25, 0x70, 0, 0, 0, 0, 0, 3, 0xc0, 0xfc, 0, 1, 0x0e, 0xc0, 0, 0,
    0, 0, 0x10, 0x23, 0xd0, 0x30, 0, 0, 0, 0, 7, 0x0a, 0x74, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x28, 0x88,
    0, 0x13, 0x87,
];
const LINE_13_18: &[u8] = &[
    0x2c, 0, 0x16, 4, 0xc0, 0x4b, 0x25, 0x58, 0, 0, 0, 0, 0, 1, 0xe0, 0x7e, 0, 0, 0x87, 0x60, 0, 0,
    0, 0, 8, 0x11, 0xe8, 0x18, 0, 0, 0, 0, 3, 0x85, 0x3a, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0x94, 0x44, 0,
    0x5c, 0xa9,
];
const UNKNOWN: &[u8] = &[4, 0, 6, 0x18, 0xc0, 0x4b, 0x40, 0x3d, 0x90]; // ordinary type 99, handle 45
const ROOT18:&str="3f002001c050255a00008740000000000000440000000000000023010000000000003c2ff0000000000000040c0000000000004100000000000000e03fa451105130b0d3";
const ROOT10:&str="3f002101c050257400010e8000000000000088000000000000004602000000000000785fe000000000000008180000000000008200000000000001c07f48a220a260edcb";

fn layer_line(v: DwgVersion) -> (&'static [u8], &'static [u8]) {
    if v == DwgVersion::R2010 {
        (LAYER_10, LINE_10)
    } else {
        (LAYER_13_18, LINE_13_18)
    }
}
fn crc(data: &[u8]) -> [u8; 2] {
    // Test-side bit recurrence for the already-plain fixture only.
    let mut x = 0xc0c1u16;
    for n in data.iter().flat_map(|b| (0..8).map(move |i| (b >> i) & 1)) {
        x = (x >> 1) ^ (((x ^ u16::from(n)) & 1) * 0xa001);
    }
    x.to_be_bytes()
}
fn page(out: &mut Vec<u8>, rows: &[u8]) {
    let start = out.len();
    out.extend_from_slice(&((2 + rows.len()) as u16).to_be_bytes());
    out.extend_from_slice(rows);
    let c = crc(&out[start..]);
    out.extend(c);
}
fn plain_record_identity(kind: u8, id: u8) -> Vec<u8> {
    // Minimal identity-only framing, not a BLOCK_HEADER body or container.
    // Native type and absolute handle are authored; no field payload is
    // invented or interpreted. This is used solely by the identity receipt.
    let mut bits = Vec::new();
    let mut put = |n: u8, value: u8| {
        for i in (0..n).rev() {
            bits.push((value >> i) & 1)
        }
    };
    put(2, 0);
    put(8, kind);
    put(8, 1);
    put(8, id);
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let bytes = bits
        .chunks(8)
        .map(|row| row.iter().fold(0u8, |a, b| 2 * a + b))
        .collect::<Vec<_>>();
    let mut out = (bytes.len() as u16).to_le_bytes().to_vec();
    out.push(6);
    out.extend(bytes);
    let c = crc(&out);
    out.extend([c[1], c[0]]);
    out
}
fn hex(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks_exact(2)
        .map(|s| u8::from_str_radix(std::str::from_utf8(s).unwrap(), 16).unwrap())
        .collect()
}
struct Fixture {
    bytes: Vec<u8>,
    sections: Vec<PublicSectionRow>,
    pages: Vec<PublicPageRow>,
    handles_bytes: usize,
    objects_bytes: usize,
}
fn fixture(v: DwgVersion, incomplete: bool, other: bool) -> Fixture {
    let (layer, line) = layer_line(v);
    let mut objects = [b"\xca\x0d\x00\x00".as_slice(), line, layer].concat();
    let mut handles = Vec::new();
    page(&mut handles, &[16, 53, 28, 0x40 | 49]); // exact existing two object offsets
    if incomplete {
        assert_eq!(objects.len(), 88);
        objects.extend([0xf0, 0xf1, 0xf2]); // unindexed logical bytes, no inference
        objects.extend_from_slice(UNKNOWN);
        page(&mut handles, &[45, 0x80 | 91, 0]);
    }
    page(&mut handles, &[]);
    transport_fixture(&objects, &handles, incomplete, other)
}
fn transport_fixture(objects: &[u8], handles: &[u8], unclaimed: bool, other: bool) -> Fixture {
    // Physically place packed logical pages in a different order. Store-only:
    // no compression, protected fields, original archive offsets, or raw file.
    let mut bytes = if unclaimed { vec![0xe0, 0xe1] } else { vec![] };
    let mut pages = vec![];
    let mut add = |id, section, offset: usize, data: &[u8]| {
        let stored = bytes.len();
        bytes.extend_from_slice(data);
        pages.push(PublicPageRow {
            id,
            section,
            stored_offset: stored as u64,
            stored_len: data.len() as u64,
            logical_offset: offset as u64,
            decoded_len: data.len() as u64,
            access: PublicSectionAccess::Plain,
            codec: PublicSectionCodec::Stored,
        });
    };
    add(127, OBJECTS, 17, &objects[17..]);
    if other {
        add(305, OTHER, 0, b"clear caller-supplied other role");
    }
    add(301, HANDLES, 3, &handles[3..]);
    add(102, OBJECTS, 0, &objects[..17]);
    add(104, HANDLES, 0, &handles[..3]);
    if unclaimed {
        bytes.push(0xe2);
    }
    pages.reverse();
    let mut sections = vec![
        PublicSectionRow {
            id: OBJECTS,
            decoded_len: objects.len() as u64,
        },
        PublicSectionRow {
            id: HANDLES,
            decoded_len: handles.len() as u64,
        },
    ];
    if other {
        sections.push(PublicSectionRow {
            id: OTHER,
            decoded_len: b"clear caller-supplied other role".len() as u64,
        });
    }
    Fixture {
        bytes,
        sections,
        pages,
        handles_bytes: handles.len(),
        objects_bytes: objects.len(),
    }
}

#[test]
fn f3_clear_record_and_source_header_marker_have_distinct_admission() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let (layer, line) = layer_line(v);
        let expected = read_plain_dwg_records(
            v,
            DwgUnits::Millimetres,
            &[
                PlainDwgRecord {
                    handle: 44,
                    bytes: line,
                },
                PlainDwgRecord {
                    handle: 16,
                    bytes: layer,
                },
            ],
        )
        .unwrap();
        assert_eq!(expected.layers[&16].name, "墙A");
        let [Curve3D::Line { start, end }] = expected.entities[0].curves.as_slice() else {
            panic!("not analytic LINE")
        };
        assert_eq!(
            (*start, *end),
            (Vec3::new(1., 0., 0.), Vec3::new(3., 0., 0.))
        );
        for signature in [b"AC1024", b"AC1027", b"AC1032"] {
            assert_eq!(
                read_plain_dwg_records(
                    v,
                    DwgUnits::Millimetres,
                    &[PlainDwgRecord {
                        handle: 1,
                        bytes: signature
                    }]
                )
                .unwrap_err(),
                DwgNativeError::WholeFileNotSupported
            );
        }
    }
}
fn block_fixture(v: DwgVersion) -> (SuppliedBlockHeader, Vec<(u64, Vec<u8>)>) {
    let (layer, line) = layer_line(v);
    let h = SuppliedBlockHeader {
        source_id: SOURCE,
        field_evidence_id: 9001,
        profile: SuppliedBlockProfile::StaticLocal,
        definition: StaticBlockDefinition {
            handle: 0x30,
            name: "Fixture-local".into(),
            base_point: [3., -1., 0.],
        },
        block_control: 0x20,
        block_begin: 0x21,
        block_end: 0x22,
        // The LINE identity is supplied membership; its actual owner/geometry
        // is deliberately NOT decoded by the block metadata receipt.
        ordered_members: vec![44],
        insert_backlinks: vec![0x40],
        block_local_units: Some(1),
    };
    let mut rows = vec![
        (16, layer.to_vec()),
        (44, line.to_vec()),
        (0x20, plain_record_identity(48, 0x20)),
        (0x30, plain_record_identity(49, 0x30)),
        (0x21, plain_record_identity(4, 0x21)),
        (0x22, plain_record_identity(5, 0x22)),
        (
            0x40,
            hex(if v == DwgVersion::R2010 {
                ROOT10
            } else {
                ROOT18
            }),
        ),
    ];
    rows.reverse();
    (h, rows)
}
fn sourced(rows: &[(u64, Vec<u8>)]) -> Vec<SourcedPlainBlockRecord<'_>> {
    rows.iter()
        .map(|(handle, bytes)| SourcedPlainBlockRecord {
            source_id: SOURCE,
            record: PlainDwgRecord {
                handle: *handle,
                bytes,
            },
        })
        .collect()
}
#[test]
fn f3_supplied_block_identity_and_actual_insert_are_distinct_receipts() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let (h, rows) = block_fixture(v);
        let records = sourced(&rows);
        let inv = reconcile_supplied_block_metadata(
            LogicalAdmission::VerifiedUnprotected,
            v,
            SOURCE,
            std::slice::from_ref(&h),
            &records,
        )
        .unwrap();
        assert!(inv.is_supplied_reference_subgraph_reconciled());
        assert_eq!(inv.supplied_headers[&0x30], h);
        assert_eq!(inv.receipts.len(), 7);
        assert_eq!(
            inv.receipts
                .iter()
                .map(|r| (r.handle, r.role))
                .collect::<Vec<_>>(),
            [
                (16, BlockRecordRole::ValidatedLayerIdentity),
                (0x20, BlockRecordRole::ControlIdentityOnly),
                (0x21, BlockRecordRole::BoundaryIdentityOnly),
                (0x22, BlockRecordRole::BoundaryIdentityOnly),
                (44, BlockRecordRole::SuppliedMemberIdentityOnly),
                (0x30, BlockRecordRole::SuppliedHeaderIdentity),
                (0x40, BlockRecordRole::DecodedStaticInsert)
            ]
        );
        assert!(inv.receipts.iter().all(|r| r.exclusion.is_none()));
        let graph = inv.reference_graph.unwrap();
        let insert = &graph.references[&0x40];
        assert_eq!(
            (insert.owner, insert.block_header, insert.layer),
            (None, 0x30, 16)
        );
        assert_eq!(insert.insertion, [2.5, -3., 1.]);
        assert_eq!(insert.scale, [-1., 2., 4.]);
        assert_eq!(insert.rotation_radians, 0.5);
        assert_eq!(graph.definitions[&0x30].base_point, [3., -1., 0.]);
        // Block-local units are unchanged supplied metadata, never used to
        // rescale the actual native transform or imply whole drawing units.
        assert_eq!(h.block_local_units, Some(1));
    }
}
#[test]
fn f3_block_exclusions_and_source_conflict_never_emit_partial_graph() {
    let v = DwgVersion::R2018;
    let mut fixture = block_fixture(v);
    fixture.1.push((45, UNKNOWN.to_vec()));
    let rows = sourced(&fixture.1);
    let report = inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        std::slice::from_ref(&fixture.0),
        &rows,
    )
    .unwrap();
    assert!(
        !report.is_supplied_reference_subgraph_reconciled() && report.reference_graph.is_none()
    );
    let excluded = report
        .receipts
        .iter()
        .filter(|r| r.role == BlockRecordRole::Excluded)
        .collect::<Vec<_>>();
    assert_eq!(excluded.len(), 1);
    assert_eq!(excluded[0].handle, 45);
    assert_eq!(excluded[0].object_type, 99);
    assert!(excluded[0].exclusion.is_some());
    assert!(reconcile_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        std::slice::from_ref(&fixture.0),
        &rows
    )
    .is_err());
    let (h, records) = block_fixture(v);
    let mut rows = sourced(&records);
    rows[0].source_id = SOURCE + 1;
    assert!(inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        std::slice::from_ref(&h),
        &rows
    )
    .is_err());
    let rows = sourced(&records);
    for admission in [LogicalAdmission::Protected, LogicalAdmission::Unverified] {
        assert!(inspect_supplied_block_metadata(
            admission,
            v,
            SOURCE,
            std::slice::from_ref(&h),
            &rows
        )
        .is_err());
    }
    let mut wrong = h.clone();
    wrong.insert_backlinks.clear();
    assert!(inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        &[wrong],
        &rows
    )
    .is_err());
    let mut external = h.clone();
    external.profile = SuppliedBlockProfile::ExternalOrDependent;
    let excluded = inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        &[external],
        &rows,
    )
    .unwrap();
    assert!(
        excluded.reference_graph.is_none() && !excluded.is_supplied_reference_subgraph_reconciled()
    );
}

fn roles(f: &Fixture) -> Vec<PublicSectionRoleClaim> {
    f.sections
        .iter()
        .rev()
        .map(|s| PublicSectionRoleClaim {
            source_id: SOURCE,
            section_id: s.id,
            role: match s.id {
                HANDLES => PublicLogicalRole::Handles,
                OBJECTS => PublicLogicalRole::Objects,
                OTHER => PublicLogicalRole::Other(700),
                _ => panic!(),
            },
            decoded_len: s.decoded_len,
        })
        .collect()
}
fn claims(f: &Fixture) -> Vec<PublicPageOriginClaim> {
    f.pages
        .iter()
        .rev()
        .map(|p| PublicPageOriginClaim {
            source_id: SOURCE,
            section_id: p.section,
            page_id: p.id,
            stored_offset: p.stored_offset,
            stored_len: p.stored_len,
            logical_offset: p.logical_offset,
            decoded_len: p.decoded_len,
        })
        .collect()
}
fn evidence() -> [SourcedUnitEvidence; 2] {
    [
        SourcedUnitEvidence {
            source_id: SOURCE,
            evidence: PublicUnitEvidence {
                source_field_id: 21,
                insunits: 4,
            },
        },
        SourcedUnitEvidence {
            source_id: SOURCE,
            evidence: PublicUnitEvidence {
                source_field_id: 37,
                insunits: 4,
            },
        },
    ]
}
fn manifest<'a>(
    v: DwgVersion,
    roles: &'a [PublicSectionRoleClaim],
    pages: &'a [PublicPageOriginClaim],
    units: &'a [SourcedUnitEvidence],
) -> PublicLogicalManifest<'a> {
    PublicLogicalManifest {
        source_id: SOURCE,
        version: v,
        roles,
        pages,
        units,
    }
}
fn assert_all_logical_byte_categories(
    report: &tomo_cad::dwg_native::public_manifest::PublicLogicalManifestInventory,
    f: &Fixture,
) {
    use std::collections::BTreeSet;
    let mut handles = BTreeSet::new();
    let mut objects = BTreeSet::new();
    let cover = |r: std::ops::Range<usize>, target: &mut BTreeSet<usize>| {
        for i in r {
            assert!(target.insert(i), "duplicate logical byte {i}");
        }
    };
    for frame in &report.handle_frames {
        cover(frame.length.logical_range.clone(), &mut handles);
        cover(frame.checksum.logical_range.clone(), &mut handles);
    }
    for o in &report.object_origins {
        cover(o.handle_entry_range.clone(), &mut handles);
        cover(o.object_range.clone(), &mut objects);
    }
    cover(
        report
            .objects_preamble
            .as_ref()
            .unwrap()
            .logical_range
            .clone(),
        &mut objects,
    );
    for span in &report.unindexed_object_origins {
        cover(span.logical_range.clone(), &mut objects);
    }
    assert_eq!(handles, (0..f.handles_bytes).collect());
    assert_eq!(objects, (0..f.objects_bytes).collect());
}
#[test]
fn f3_complete_packed_clear_manifest_binds_actual_object_and_handles_page_origins() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let f = fixture(v, false, false);
        let proof = verify_public_dwg_sections(
            v,
            PublicSectionAccess::Plain,
            &f.bytes,
            &f.sections,
            &f.pages,
        )
        .unwrap();
        proof.require_packed_payload().unwrap();
        let r = roles(&f);
        let p = claims(&f);
        let u = evidence();
        let policy = DwgUnitsPolicy::Explicit(DwgUnits::Millimetres);
        let report =
            inspect_public_logical_manifest(&proof, manifest(v, &r, &p, &u), policy).unwrap();
        assert!(report.is_complete() && report.omissions.is_empty());
        assert_all_logical_byte_categories(&report, &f);
        assert_eq!(
            report
                .handle_frames
                .iter()
                .map(|x| (
                    x.length.logical_range.clone(),
                    x.checksum.logical_range.clone()
                ))
                .collect::<Vec<_>>(),
            [(0..2, 6..8), (8..10, 10..12)]
        );
        assert_eq!(
            report.objects_preamble.as_ref().unwrap().logical_range,
            0..4
        );
        assert!(report.unindexed_object_origins.is_empty());
        assert_eq!((report.source_id, report.version), (SOURCE, v));
        let res = report.units.as_ref().unwrap();
        assert_eq!(
            res.origin,
            UnitResolutionOrigin::SourceDeclarationConfirmedByCaller
        );
        assert_eq!(
            res.metres_per_unit,
            ExactMetresScale {
                numerator: 1,
                denominator: 1000
            }
        );
        assert_eq!(res.evidence, [u[0].evidence, u[1].evidence]);
        let handles = report.handles.unwrap();
        assert_eq!(
            (
                handles.section_bytes,
                handles.map_page_count,
                handles.framing_bytes,
                handles.indexed_entry_bytes,
                handles.indexed_handles
            ),
            (f.handles_bytes, 2, 8, 4, 2)
        );
        let o = report.objects.as_ref().unwrap();
        assert_eq!(o.source_insunits, Some(4));
        assert_eq!(o.coverage.section_bytes, f.objects_bytes);
        assert_eq!(o.selected.layers[&16].name, "墙A");
        assert_eq!(
            o.objects
                .iter()
                .map(|r| (r.handle, r.disposition))
                .collect::<Vec<_>>(),
            [
                (16, LogicalObjectDisposition::LayerMetadata),
                (44, LogicalObjectDisposition::ExactGeometry)
            ]
        );
        let [Curve3D::Line { start, end }] = o.selected.entities[0].curves.as_slice() else {
            panic!("not LINE")
        };
        assert_eq!(
            (*start, *end),
            (Vec3::new(1., 0., 0.), Vec3::new(3., 0., 0.))
        );
        // Actual source pages across both the logical Handles entry and Objects record.
        let layer = report
            .object_origins
            .iter()
            .find(|x| x.handle == 16)
            .unwrap();
        let line = report
            .object_origins
            .iter()
            .find(|x| x.handle == 44)
            .unwrap();
        assert_eq!(layer.handle_entry_range, 2..4);
        assert_eq!(
            layer
                .handle_pages
                .iter()
                .map(|s| (s.page_id, s.logical_range.clone()))
                .collect::<Vec<_>>(),
            [(104, 2..3), (301, 3..4)]
        );
        assert_eq!(line.object_range, 4..53);
        assert_eq!(line.handle_entry_range, 4..6);
        assert_eq!(line.map_page_index, 0);
        assert_eq!(
            line.object_pages
                .iter()
                .map(|s| (
                    s.page_id,
                    s.logical_range.clone(),
                    s.page_local_range.clone()
                ))
                .collect::<Vec<_>>(),
            [(102, 4..17, 4..17), (127, 17..53, 0..36)]
        );
        assert!(line
            .object_pages
            .iter()
            .all(|s| s.section_id == OBJECTS && s.codec == PublicSectionCodec::Stored));
        assert!(report
            .sections
            .iter()
            .all(|s| s.processed && s.pages.iter().all(|p| p.source_bound)));
        let strict = read_public_logical_manifest(&proof, manifest(v, &r, &p, &u), policy).unwrap();
        assert_eq!(strict.objects.selected, o.selected);
        assert_eq!(strict.object_origins, report.object_origins);
        // Reordering caller claims doesn't change logical origin accounting.
        let mut r2 = r.clone();
        r2.reverse();
        let mut p2 = p.clone();
        p2.reverse();
        let second =
            read_public_logical_manifest(&proof, manifest(v, &r2, &p2, &u), policy).unwrap();
        assert_eq!(strict, second);
    }
}
#[test]
fn f3_incomplete_clear_inventory_keeps_all_reconciled_omissions_without_strict_success() {
    let v = DwgVersion::R2018;
    let f = fixture(v, true, true);
    let proof = verify_public_dwg_sections(
        v,
        PublicSectionAccess::Plain,
        &f.bytes,
        &f.sections,
        &f.pages,
    )
    .unwrap();
    let r = roles(&f);
    let p = claims(&f);
    let u = evidence();
    let policy = DwgUnitsPolicy::RequireInsunits;
    let report = inspect_public_logical_manifest(&proof, manifest(v, &r, &p, &u), policy).unwrap();
    assert!(!report.is_complete());
    assert_all_logical_byte_categories(&report, &f);
    assert_eq!(report.unindexed_object_origins.len(), 1);
    assert_eq!(report.unindexed_object_origins[0].logical_range, 88..91);
    assert_eq!(report.unindexed_object_origins[0].pages[0].page_id, 127);
    assert_eq!(report.handle_frames.len(), 3);
    assert_eq!(
        report.omissions.unclaimed_stored,
        [0..2, f.bytes.len() - 1..f.bytes.len()]
    );
    assert_eq!(report.omissions.unprocessed_sections, [OTHER]);
    assert_eq!(report.omissions.excluded_objects, 1);
    assert_eq!(report.omissions.unindexed_objects_ranges, 1);
    let objects = report.objects.as_ref().unwrap();
    assert_eq!(objects.unindexed, [88..91]);
    assert_eq!(objects.excluded.len(), 1);
    assert_eq!(
        (objects.excluded[0].handle, objects.excluded[0].object_type),
        (45, 99)
    );
    assert_eq!(objects.excluded[0].byte_range, 91..100);
    assert_eq!(
        report
            .object_origins
            .iter()
            .find(|r| r.handle == 45)
            .unwrap()
            .disposition,
        LogicalObjectDisposition::Excluded
    );
    assert_eq!(objects.selected.entities.len(), 1);
    assert_eq!(
        read_public_logical_manifest(&proof, manifest(v, &r, &p, &u), policy).unwrap_err(),
        PublicManifestError::Incomplete(report.omissions.clone())
    );
    // Unbound required pages or missing roles prevent even diagnostic
    // object decode from being presented as a supplied role association.
    let no_prefix = p
        .iter()
        .copied()
        .filter(|p| p.page_id != 102)
        .collect::<Vec<_>>();
    let unbound =
        inspect_public_logical_manifest(&proof, manifest(v, &r, &no_prefix, &u), policy).unwrap();
    assert_eq!(unbound.omissions.unbound_pages, [102]);
    assert!(unbound.objects.is_none());
    let missing = r
        .iter()
        .copied()
        .filter(|r| r.role != PublicLogicalRole::Handles)
        .collect::<Vec<_>>();
    let unassigned =
        inspect_public_logical_manifest(&proof, manifest(v, &missing, &p, &u), policy).unwrap();
    assert_eq!(
        unassigned.omissions.missing_required_roles,
        [PublicLogicalRole::Handles]
    );
    assert_eq!(unassigned.omissions.unassigned_sections, [HANDLES]);
    assert!(unassigned.objects.is_none());
}
#[test]
fn f3_source_page_and_unit_disagreements_fail_atomically() {
    let v = DwgVersion::R2018;
    let f = fixture(v, false, false);
    let proof = verify_public_dwg_sections(
        v,
        PublicSectionAccess::Plain,
        &f.bytes,
        &f.sections,
        &f.pages,
    )
    .unwrap();
    let r = roles(&f);
    let p = claims(&f);
    let u = evidence();
    let policy = DwgUnitsPolicy::RequireInsunits;
    let inspect =
        |r: &[PublicSectionRoleClaim], p: &[PublicPageOriginClaim], u: &[SourcedUnitEvidence]| {
            inspect_public_logical_manifest(&proof, manifest(v, r, p, u), policy)
        };
    let mut bad = r.clone();
    bad[0].source_id = SOURCE + 1;
    assert!(matches!(
        inspect(&bad, &p, &u),
        Err(PublicManifestError::SourceMismatch { .. })
    ));
    let mut bad = p.clone();
    bad[0].source_id = SOURCE + 1;
    assert!(matches!(
        inspect(&r, &bad, &u),
        Err(PublicManifestError::SourceMismatch { .. })
    ));
    let mut bad = u;
    bad[0].source_id = SOURCE + 1;
    assert!(matches!(
        inspect(&r, &p, &bad),
        Err(PublicManifestError::SourceMismatch { .. })
    ));
    let mut bad = p.clone();
    bad[0].stored_offset += 1;
    assert!(matches!(
        inspect(&r, &bad, &u),
        Err(PublicManifestError::PageRangeMismatch(_))
    ));
    let mut bad = p.clone();
    bad.push(p[0]);
    assert!(matches!(
        inspect(&r, &bad, &u),
        Err(PublicManifestError::DuplicatePageClaim(_))
    ));
    let mut bad = r.clone();
    bad[0].role = bad[1].role;
    assert!(matches!(
        inspect(&bad, &p, &u),
        Err(PublicManifestError::DuplicateRole(_))
    ));
    let mut bad = u;
    bad[1].evidence.insunits = 6;
    assert!(matches!(
        inspect(&r, &p, &bad),
        Err(PublicManifestError::Metadata(
            PublicMetadataError::ConflictingDeclarations { .. }
        ))
    ));
    assert!(matches!(
        inspect_public_logical_manifest(&proof, manifest(DwgVersion::R2013, &r, &p, &u), policy),
        Err(PublicManifestError::VersionMismatch)
    ));
    for admission in [
        PublicSectionAccess::Protected,
        PublicSectionAccess::Indeterminate,
    ] {
        assert!(verify_public_dwg_sections(v, admission, &[], &[], &[]).is_err());
    }
}

// These extra clear literals were emitted from the *existing independent
// E1 test fixture authors*, not production decoder output. They preserve
// exact circle/arc, polyline bulge and weighted spline semantics. The fit-only
// spline is a visible exclusion; none is a DWG file or header/page payload.
const CIRCLE_10: &str="34001404804b6570000000000003c0fc00010e8000000000000000000000000002047a0000000000000000000000000000203fa0651100d260";
const CIRCLE_13: &str="34001304804b6558000000000001e07e0000874000000000000000000000000001023d0000000000000000000000000000101fd0328880d30c";
const ARC_10: &str="44001004404ba570000000000003c0fc00010e8000000000000000000000000002047a0000000000000000000000000000203fa0600000000000000000305a88a9f643f27e511022af";
const ARC_13: &str="45001704404ba558000000000001e07e0000874000000000000000000000000001023d0000000000000000000000000000101fd0300000000000000000182d4454fb21f93f288800e607";
const POLYLINE_10: &str="59001013404be570000000000003c0fc00010e830040000000000002ca0206818000000000000000000000000000000060000000000813e80180000000002047a00000000000001e17e00000000000000000000000000000000051101186";
const POLYLINE_13: &str="5a001713404be558000000000001e07e00008741802000000000000165010340c000000000000000000000000000000030000000000409f400c0000000001023d00000000000000f0bf00000000000000000000000000000000028880035a6";
const SPLINE_10: &str="950012090056a570000000000003c0fc00010ea02814122bef26bcb5de8f88dedb5a0f7c6b03e4190380000000000000180000000000000006000000000000000180000000000000002000000000000000080000000000000002054000000000000781f80000000000813e800000000000204fa00000000000080fe80000000000000701f80000000000815e814000000000000781f94440eef2";
const SPLINE_13: &str="980015090056a558000000000001e07e0000875014290f40a0915f7935e5aef47c46f6dad07be3581f20c81c00000000000000c00000000000000030000000000000000c000000000000000100000000000000004000000000000000102a0000000000003c0fc0000000000409f4000000000001027d000000000000407f40000000000000380fc000000000040af40a0000000000003c0fca2200ab1e";
const FIT_10: &str="9a0010090056e570000000000003c0fc00010ea04810915f7935e5aef47c000000000000781f80000000000000000000000000000000000000000000000000000000000000781f8000000000000000081800000000000000000000000000000000000000000000000000000000000204fa000000000000813e800000000000203fa000000000000815e800000000000000000000000000000000005110258d";
const FIT_13: &str="9c0013090056e558000000000001e07e00008750242640848afbc9af2d77a3e0000000000003c0fc00000000000000000000000000000000000000000000000000000000000003c0fc000000000000000040c000000000000000000000000000000000000000000000000000000000001027d000000000000409f400000000000101fd00000000000040af400000000000000000000000000000000002888076e4";

fn positive_offset_entry(id: u64, offset: usize) -> Vec<u8> {
    // One authored logical Handles-map subpage per object. Offsets and
    // handles are positive and reset to zero; no original file locator.
    fn unsigned(mut v: u64, b: &mut Vec<u8>) {
        loop {
            let low = (v & 127) as u8;
            v >>= 7;
            if v == 0 {
                b.push(low);
                break;
            }
            b.push(low | 128);
        }
    }
    fn signed_positive(mut v: usize, b: &mut Vec<u8>) {
        loop {
            if v < 64 {
                b.push(v as u8);
                break;
            }
            b.push(((v & 127) as u8) | 128);
            v >>= 7;
        }
    }
    let mut b = vec![];
    unsigned(id, &mut b);
    signed_positive(offset, &mut b);
    b
}
fn all_geometry_fixture(v: DwgVersion, fit: bool) -> Fixture {
    let (layer, line) = layer_line(v);
    let records = if v == DwgVersion::R2010 {
        [
            (45, CIRCLE_10),
            (46, ARC_10),
            (47, POLYLINE_10),
            (90, SPLINE_10),
            (91, FIT_10),
        ]
    } else {
        [
            (45, CIRCLE_13),
            (46, ARC_13),
            (47, POLYLINE_13),
            (90, SPLINE_13),
            (91, FIT_13),
        ]
    };
    let mut owned = records
        .iter()
        .filter(|(id, _)| *id != 91 || fit)
        .map(|(id, bytes)| (*id, hex(bytes)))
        .collect::<Vec<_>>();
    owned.push((44, line.to_vec()));
    owned.push((16, layer.to_vec()));
    let mut objects = b"\xca\x0d\x00\x00".to_vec();
    let mut offsets = vec![];
    // Physical native-record order is deliberately not handle order.
    for (id, record) in owned {
        offsets.push((id, objects.len()));
        objects.extend(record);
    }
    offsets.sort();
    let mut handles = vec![];
    for (id, offset) in offsets {
        page(&mut handles, &positive_offset_entry(id, offset));
    }
    page(&mut handles, &[]);
    transport_fixture(&objects, &handles, false, false)
}
#[test]
fn f3_manifest_carries_every_supported_clear_curve_kind_and_explicit_fit_exclusion() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        for fit in [false, true] {
            let f = all_geometry_fixture(v, fit);
            let proof = verify_public_dwg_sections(
                v,
                PublicSectionAccess::Plain,
                &f.bytes,
                &f.sections,
                &f.pages,
            )
            .unwrap();
            let r = roles(&f);
            let p = claims(&f);
            let u = evidence();
            let report = inspect_public_logical_manifest(
                &proof,
                manifest(v, &r, &p, &u),
                DwgUnitsPolicy::RequireInsunits,
            )
            .unwrap();
            let o = report.objects.as_ref().unwrap();
            assert_eq!(
                o.selected
                    .entities
                    .iter()
                    .map(|e| e.source.handle)
                    .collect::<Vec<_>>(),
                [44, 45, 46, 47, 90]
            );
            let get = |id| {
                o.selected
                    .entities
                    .iter()
                    .find(|e| e.source.handle == id)
                    .unwrap()
            };
            assert!(matches!(get(44).curves.as_slice(), [Curve3D::Line { .. }]));
            assert!(
                matches!(get(45).curves.as_slice(),[Curve3D::Circle{radius,..}] if *radius==0.5)
            );
            assert!(
                matches!(get(46).curves.as_slice(),[Curve3D::Arc{radius,angles,..}] if *radius==0.5&&angles.max==std::f64::consts::FRAC_PI_2)
            );
            assert_eq!(get(47).curves.len(), 3);
            let [Curve3D::NurbsCurve { curve }] = get(90).curves.as_slice() else {
                panic!("lost native weighted spline")
            };
            assert_eq!(curve.degree, 2);
            assert_eq!(curve.domain(), (-2., 2.));
            assert_eq!(curve.control_points[1].weight, 0.5);
            assert_eq!(curve.control_points[1].pos, Vec3::new(2., 2., 0.5));
            assert_all_logical_byte_categories(&report, &f);
            assert_eq!(report.is_complete(), !fit);
            assert!(report.omissions.unindexed_objects_ranges == 0);
            if fit {
                assert_eq!(o.excluded.len(), 1);
                assert_eq!(o.excluded[0].handle, 91);
                assert_eq!(o.excluded[0].object_type, 0x24);
                assert_eq!(
                    report
                        .object_origins
                        .iter()
                        .find(|r| r.handle == 91)
                        .unwrap()
                        .disposition,
                    LogicalObjectDisposition::Excluded
                );
                assert!(
                    matches!(read_public_logical_manifest(&proof,manifest(v,&r,&p,&u),DwgUnitsPolicy::RequireInsunits),
               Err(PublicManifestError::Incomplete(omissions)) if omissions.excluded_objects==1)
                );
            } else {
                assert!(read_public_logical_manifest(
                    &proof,
                    manifest(v, &r, &p, &u),
                    DwgUnitsPolicy::RequireInsunits
                )
                .is_ok());
            }
        }
    }
}

// A cycle independently proved by actual eligible INSERTs must not be
// downgraded to a benign omission merely because an unrelated clear record
// was excluded. This remains scoped metadata/identity reconciliation.
#[test]
fn f3_actual_insert_cycle_found_even_with_unrelated_exclusion() {
    let v = DwgVersion::R2018;
    let (mut a, mut records) = block_fixture(v);
    const NEST:&str="31003401c050615a000087400000000000004400000000000000230180000000000000300000000000000e03fa44130511051310d4b6";
    const BACK:&str="29003401c050e15a0000874000000000000044000000000000002301c000000000000e03fa44131511051300683f";
    a.ordered_members.push(0x41);
    a.insert_backlinks.push(0x43);
    let b = SuppliedBlockHeader {
        source_id: SOURCE,
        field_evidence_id: 9002,
        profile: SuppliedBlockProfile::StaticLocal,
        definition: StaticBlockDefinition {
            handle: 0x31,
            name: "Other-local".into(),
            base_point: [0., 0., 0.],
        },
        block_control: 0x20,
        block_begin: 0x23,
        block_end: 0x24,
        ordered_members: vec![0x43],
        insert_backlinks: vec![0x41],
        block_local_units: Some(6),
    };
    records.extend([
        (0x31, plain_record_identity(49, 0x31)),
        (0x23, plain_record_identity(4, 0x23)),
        (0x24, plain_record_identity(5, 0x24)),
        (0x41, hex(NEST)),
        (0x43, hex(BACK)),
        (45, UNKNOWN.to_vec()),
    ]);
    let rows = sourced(&records);
    let error = inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        v,
        SOURCE,
        &[a, b],
        &rows,
    )
    .unwrap_err();
    assert_eq!(
        error,
        DwgNativeError::Malformed("cyclic nested INSERT definitions")
    );
}
