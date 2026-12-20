//! End-to-end synthetic *logical section* fixtures. These byte arrays are
//! authored native object records, not bytes taken from a DWG file.
use super::{
    inspect_verified_public_dwg_objects,
    object_directory::{
        DwgUnitsPolicy, LogicalAdmission, LogicalDirectoryError, LogicalObjectDisposition,
        LogicalObjectsCoverage,
    },
    public_metadata::{
        resolve_public_units, ExactMetresScale, PublicUnitEvidence, UnitResolutionOrigin,
    },
    read_verified_public_dwg_objects,
    section_directory::{
        verify_public_dwg_sections, PublicPageRow, PublicSectionAccess, PublicSectionCodec,
        PublicSectionRow,
    },
    DwgNativeError, DwgUnits, DwgVersion, PublicDwgObjectSections,
};
use tomo_nurbs::brep::v2::Curve3D;

// Public object records: handle 16 LAYER "墙A"; handle 44 LINE
// (1000, 0, 0) -> (3000, 0, 0) on layer 16. The latter two releases
// share the clear record layout used by this fixture. These are data
// literals, not output from a production encoder under test.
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
const UNKNOWN: &[u8] = &[4, 0, 6, 0x18, 0xc0, 0x4b, 0x40, 0x3d, 0x90]; // type 99, handle 45

fn map_page(out: &mut Vec<u8>, rows: &[u8]) {
    let start = out.len();
    out.extend_from_slice(&((2 + rows.len()) as u16).to_be_bytes());
    out.extend_from_slice(rows);
    // Independent conventional CRC-16 recurrence over authored map bytes.
    let mut crc = 0xc0c1u16;
    for bit in out[start..]
        .iter()
        .flat_map(|v| (0..8).map(move |i| (v >> i) & 1))
    {
        let feedback = (crc ^ u16::from(bit)) & 1;
        crc = (crc >> 1) ^ (feedback * 0xa001);
    }
    out.extend_from_slice(&crc.to_be_bytes());
}

struct Fixture {
    payload: Vec<u8>,
    sections: Vec<PublicSectionRow>,
    pages: Vec<PublicPageRow>,
}

fn fixture(version: DwgVersion, incomplete: bool) -> Fixture {
    let (layer, line) = match version {
        DwgVersion::R2010 => (LAYER_10, LINE_10),
        DwgVersion::R2013 | DwgVersion::R2018 => (LAYER_13_18, LINE_13_18),
    };
    let mut objects = [b"\xca\x0d\x00\x00".as_slice(), line, layer].concat();
    let mut handles = Vec::new();
    // Handle 16 @ 53 (LAYER), then handle +28 @ -49 (LINE).
    map_page(&mut handles, &[16, 53, 28, 0x40 | 49]);
    if incomplete {
        assert_eq!(objects.len(), 88);
        objects.extend_from_slice(&[0xf0, 0xf1, 0xf2]); // unindexed logical span
        objects.extend_from_slice(UNKNOWN);
        map_page(&mut handles, &[45, 0x80 | 91, 0]); // independent page: handle 45 @ 91
    }
    map_page(&mut handles, &[]);
    // One source record straddles two external pages. The packed provider
    // stores the Objects tail first and the Objects prefix last; nonordered
    // section and page declarations further distinguish the two orderings.
    let (first, codec) = match version {
        DwgVersion::R2010 => (
            [&[5][..], &objects[..8], &[0x11][..]].concat(),
            PublicSectionCodec::Ac18Lz77,
        ),
        _ => (
            [&[0][..], &objects[..8]].concat(),
            PublicSectionCodec::Ac21Lz77,
        ),
    };
    // Report physical public-buffer gaps independently of unindexed
    // logical Objects spans. Gap bytes are not part of any page.
    let (prefix, suffix): (&[u8], &[u8]) = if incomplete {
        (&[0xe0, 0xe1], &[0xe2])
    } else {
        (&[], &[])
    };
    let payload = [prefix, &objects[8..], &handles[..], &first[..], suffix].concat();
    let page = |id, section, offset: usize, stored: usize, logical: usize, size: usize, codec| {
        PublicPageRow {
            id,
            section,
            stored_offset: (prefix.len() + offset) as u64,
            stored_len: stored as u64,
            logical_offset: logical as u64,
            decoded_len: size as u64,
            access: PublicSectionAccess::Plain,
            codec,
        }
    };
    let stored = PublicSectionCodec::Stored;
    let pages = vec![
        page(80, 7, 0, objects.len() - 8, 8, objects.len() - 8, stored),
        page(
            71,
            2,
            objects.len() - 8,
            handles.len(),
            0,
            handles.len(),
            stored,
        ),
        page(
            93,
            7,
            objects.len() - 8 + handles.len(),
            first.len(),
            0,
            8,
            codec,
        ),
    ];
    let sections = vec![
        PublicSectionRow {
            id: 7,
            decoded_len: objects.len() as u64,
        },
        PublicSectionRow {
            id: 2,
            decoded_len: handles.len() as u64,
        },
    ];
    Fixture {
        payload,
        sections,
        pages,
    }
}

// Include this file as a submodule of an external parity probe and re-export
// tomo_cad::dwg_native::* in the parent module. Call this *same* routine on
// native/Node WASM; compare complete receipts with cmp, not printed counts.
pub fn e1_public_regression_receipt() -> Vec<u8> {
    let mut bytes = b"tomo:e1:public-logical/2\0".to_vec();
    let append_u64 = |bytes: &mut Vec<u8>, n: u64| bytes.extend_from_slice(&n.to_le_bytes());
    for (tag, version) in [
        (24, DwgVersion::R2010),
        (27, DwgVersion::R2013),
        (32, DwgVersion::R2018),
    ] {
        bytes.push(tag);
        let policy = DwgUnitsPolicy::RequireInsunits;
        let supplied_field = PublicUnitEvidence {
            source_field_id: 119,
            insunits: 4,
        };
        let units = resolve_public_units(
            LogicalAdmission::VerifiedUnprotected,
            &[supplied_field],
            policy,
        )
        .unwrap();
        assert_eq!(units.units, DwgUnits::Millimetres);
        assert_eq!(units.origin, UnitResolutionOrigin::SourceDeclaration);
        assert_eq!(
            units.metres_per_unit,
            ExactMetresScale {
                numerator: 1,
                denominator: 1000
            }
        );
        assert_eq!(units.evidence, [supplied_field]);
        bytes.push(match units.origin {
            UnitResolutionOrigin::SourceDeclaration => 0,
            UnitResolutionOrigin::SourceDeclarationConfirmedByCaller => 1,
            UnitResolutionOrigin::ExplicitForMissingSource => 2,
            UnitResolutionOrigin::ExplicitForUnitlessSource => 3,
        });
        for n in [
            u64::from(units.metres_per_unit.numerator),
            u64::from(units.metres_per_unit.denominator),
            units.evidence[0].source_field_id,
            u64::from(units.evidence[0].insunits),
        ] {
            append_u64(&mut bytes, n);
        }
        let roles = PublicDwgObjectSections {
            handles: 2,
            objects: 7,
            source_insunits: Some(units.evidence[0].insunits),
        };
        for incomplete in [false, true] {
            let f = fixture(version, incomplete);
            let verified = verify_public_dwg_sections(
                version,
                PublicSectionAccess::Plain,
                &f.payload,
                &f.sections,
                &f.pages,
            )
            .unwrap();
            let gaps = verified.unclaimed_stored_ranges();
            if incomplete {
                assert_eq!(gaps, [0..2, f.payload.len() - 1..f.payload.len()]);
                assert_eq!(
                    verified.require_packed_payload(),
                    Err(DwgNativeError::Malformed(
                        "unclaimed bytes in packed public DWG payload"
                    ))
                );
            } else {
                assert!(gaps.is_empty());
                verified.require_packed_payload().unwrap();
            }
            append_u64(&mut bytes, gaps.len() as u64);
            for span in gaps {
                append_u64(&mut bytes, span.start as u64);
                append_u64(&mut bytes, span.end as u64);
            }
            let diag = inspect_verified_public_dwg_objects(&verified, roles, policy).unwrap();
            assert_eq!(diag.is_complete(), !incomplete);
            assert_eq!(
                diag.coverage,
                if incomplete {
                    LogicalObjectsCoverage {
                        section_bytes: 100,
                        preamble_bytes: 4,
                        framed_record_bytes: 93,
                        unindexed_bytes: 3,
                    }
                } else {
                    LogicalObjectsCoverage {
                        section_bytes: 88,
                        preamble_bytes: 4,
                        framed_record_bytes: 84,
                        unindexed_bytes: 0,
                    }
                }
            );
            for n in [
                diag.coverage.section_bytes,
                diag.coverage.preamble_bytes,
                diag.coverage.framed_record_bytes,
                diag.coverage.unindexed_bytes,
            ] {
                append_u64(&mut bytes, n as u64);
            }
            let strict = read_verified_public_dwg_objects(&verified, roles, policy);
            let mut expected_index = vec![
                (16, 51, 53..88, LogicalObjectDisposition::LayerMetadata),
                (44, 19, 4..53, LogicalObjectDisposition::ExactGeometry),
            ];
            if incomplete {
                expected_index.push((45, 99, 91..100, LogicalObjectDisposition::Excluded));
            }
            assert_eq!(
                diag.objects
                    .iter()
                    .map(|r| (r.handle, r.object_type, r.byte_range.clone(), r.disposition))
                    .collect::<Vec<_>>(),
                expected_index
            );
            if incomplete {
                assert_eq!(
                    strict.unwrap_err(),
                    LogicalDirectoryError::Incomplete {
                        excluded: 1,
                        unindexed: 1
                    }
                );
                assert_eq!(diag.excluded.len(), 1);
                let item = &diag.excluded[0];
                assert_eq!(
                    (item.handle, item.object_type, item.byte_range.clone()),
                    (45, 99, 91..100)
                );
                assert_eq!(diag.unindexed, [88..91]);
                bytes.push(1);
                for n in [
                    item.handle,
                    u64::from(item.object_type),
                    item.byte_range.start as u64,
                    item.byte_range.end as u64,
                    diag.unindexed[0].start as u64,
                    diag.unindexed[0].end as u64,
                ] {
                    append_u64(&mut bytes, n);
                }
            } else {
                let complete = strict.unwrap();
                assert_eq!(complete.selected, diag.selected);
                assert_eq!(complete.coverage, diag.coverage);
                assert_eq!(complete.objects, diag.objects);
                assert!(diag.excluded.is_empty() && diag.unindexed.is_empty());
                bytes.push(0);
            }
            assert_eq!(diag.source_insunits, Some(4));
            assert_eq!(diag.selected.source_units, units.units);
            assert_eq!(diag.selected.layers.len(), 1);
            let layer = &diag.selected.layers[&16];
            assert_eq!(layer.name, "墙A");
            assert_eq!(diag.selected.entities.len(), 1);
            let entity = &diag.selected.entities[0];
            assert_eq!((entity.source.handle, entity.source.layer_handle), (44, 16));
            let [Curve3D::Line { start, end }] = entity.curves.as_slice() else {
                panic!("expected one analytic line");
            };
            let coords = [start.x, start.y, start.z, end.x, end.y, end.z];
            assert_eq!(coords, [1., 0., 0., 3., 0., 0.]);
            bytes.extend_from_slice(layer.name.as_bytes());
            for n in [
                layer.layer_control,
                u64::from(layer.flags),
                u64::from(layer.color_index),
                u64::from(layer.color_value),
                entity.source.handle,
                entity.source.layer_handle,
            ] {
                append_u64(&mut bytes, n);
            }
            for x in coords {
                append_u64(&mut bytes, x.to_bits());
            }
            for item in &diag.objects {
                bytes.push(match item.disposition {
                    LogicalObjectDisposition::ExactGeometry => 0,
                    LogicalObjectDisposition::LayerMetadata => 1,
                    LogicalObjectDisposition::Excluded => 2,
                });
                for n in [
                    item.handle,
                    u64::from(item.object_type),
                    item.byte_range.start as u64,
                    item.byte_range.end as u64,
                ] {
                    append_u64(&mut bytes, n);
                }
            }
        }
    }
    bytes
}

#[test]
fn e1_public_regression_multisection_three_releases_and_atomic_diagnostic() {
    let receipt = e1_public_regression_receipt();
    assert_eq!(receipt, e1_public_regression_receipt());
}
