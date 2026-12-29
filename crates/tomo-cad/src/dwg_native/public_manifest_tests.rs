//! Independent authored clear logical records from the E1 public fixture.
//! Not a byte slice of any raw DWG, protected or otherwise.
use super::*;
use crate::dwg_native::{
    section_directory::{
        verify_public_dwg_sections, PublicPageRow, PublicSectionAccess, PublicSectionRow,
    },
    DwgUnits,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;

const SOURCE: u64 = 42;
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
const UNKNOWN: &[u8] = &[4, 0, 6, 0x18, 0xc0, 0x4b, 0x40, 0x3d, 0x90];
fn page(out: &mut Vec<u8>, rows: &[u8]) {
    let start = out.len();
    out.extend_from_slice(&((rows.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(rows);
    // Independent conventional CRC recurrence, not production helper.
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
    v: DwgVersion,
    payload: Vec<u8>,
    sections: Vec<PublicSectionRow>,
    pages: Vec<PublicPageRow>,
    claims: Vec<PublicPageOriginClaim>,
    roles: Vec<PublicSectionRoleClaim>,
    units: Vec<SourcedUnitEvidence>,
}
impl Fixture {
    fn proof(&self) -> VerifiedPublicDwgSections<'_> {
        verify_public_dwg_sections(
            self.v,
            PublicSectionAccess::Plain,
            &self.payload,
            &self.sections,
            &self.pages,
        )
        .unwrap()
    }
    fn manifest(&self) -> PublicLogicalManifest<'_> {
        PublicLogicalManifest {
            source_id: SOURCE,
            version: self.v,
            roles: &self.roles,
            pages: &self.claims,
            units: &self.units,
        }
    }
}
fn fixture(v: DwgVersion, incomplete: bool, bad_crc: bool) -> Fixture {
    let (line, layer) = if v == DwgVersion::R2010 {
        (LINE_10, LAYER_10)
    } else {
        (LINE_13_18, LAYER_13_18)
    };
    let mut objects = [b"\xca\x0d\0\0".as_slice(), line, layer].concat();
    assert_eq!(objects.len(), 88);
    let mut handles = vec![];
    page(&mut handles, &[16, 53, 28, 0x40 | 49]); // LAYER then LINE, descending object offset.
    if incomplete {
        objects.extend_from_slice(&[0x31, 0x32, 0x33]); // not indexed or interpreted
        objects.extend_from_slice(UNKNOWN);
        page(&mut handles, &[45, 0x80 | 91, 0]);
    }
    page(&mut handles, &[]);
    if bad_crc {
        handles[6] ^= 1;
    }
    // Reordered public payload pages. Handles row 16 straddles H1/H2;
    // LINE straddles O1/O2, LAYER straddles O2/O3. No raw addresses.
    let mut payload = if incomplete { vec![0xee, 0xed] } else { vec![] };
    let mut pages = vec![];
    let mut push = |id, section, logical: usize, bytes: &[u8]| {
        let off = payload.len();
        payload.extend(bytes);
        pages.push(PublicPageRow {
            id,
            section,
            stored_offset: off as u64,
            stored_len: bytes.len() as u64,
            logical_offset: logical as u64,
            decoded_len: bytes.len() as u64,
            access: PublicSectionAccess::Plain,
            codec: PublicSectionCodec::Stored,
        });
    };
    push(83, 7, 60, &objects[60..]);
    push(22, 2, 3, &handles[3..]);
    push(81, 7, 0, &objects[..8]);
    push(21, 2, 0, &handles[..3]);
    push(82, 7, 8, &objects[8..60]);
    if incomplete {
        push(99, 99, 0, b"not decoded");
    }
    if incomplete {
        payload.push(0xef);
    }
    let mut sections = vec![
        PublicSectionRow {
            id: 7,
            decoded_len: objects.len() as u64,
        },
        PublicSectionRow {
            id: 2,
            decoded_len: handles.len() as u64,
        },
    ];
    let mut roles = vec![
        PublicSectionRoleClaim {
            source_id: SOURCE,
            section_id: 7,
            role: PublicLogicalRole::Objects,
            decoded_len: objects.len() as u64,
        },
        PublicSectionRoleClaim {
            source_id: SOURCE,
            section_id: 2,
            role: PublicLogicalRole::Handles,
            decoded_len: handles.len() as u64,
        },
    ];
    if incomplete {
        sections.push(PublicSectionRow {
            id: 99,
            decoded_len: 11,
        });
        roles.push(PublicSectionRoleClaim {
            source_id: SOURCE,
            section_id: 99,
            role: PublicLogicalRole::Other(5),
            decoded_len: 11,
        });
    }
    let claims = pages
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
        .collect();
    Fixture {
        v,
        payload,
        sections,
        pages,
        claims,
        roles,
        units: vec![SourcedUnitEvidence {
            source_id: SOURCE,
            evidence: PublicUnitEvidence {
                source_field_id: 113,
                insunits: 4,
            },
        }],
    }
}
const REQUIRE: DwgUnitsPolicy = DwgUnitsPolicy::RequireInsunits;
#[test]
fn public_manifest_three_release_complete_exact_origins() {
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let f = fixture(v, false, false);
        let proof = f.proof();
        let d = inspect_public_logical_manifest(&proof, f.manifest(), REQUIRE).unwrap();
        assert!(d.is_complete());
        assert_eq!(
            d.handles,
            Some(PublicHandleCoverage {
                section_bytes: 12,
                map_page_count: 2,
                framing_bytes: 8,
                indexed_entry_bytes: 4,
                indexed_handles: 2
            })
        );
        assert_eq!(
            d.sections
                .iter()
                .map(|s| (s.section_id, s.role, s.processed))
                .collect::<Vec<_>>(),
            [
                (2, Some(PublicLogicalRole::Handles), true),
                (7, Some(PublicLogicalRole::Objects), true)
            ]
        );
        assert!(d
            .sections
            .iter()
            .flat_map(|s| &s.pages)
            .all(|p| p.source_bound));
        assert_eq!(
            d.object_origins
                .iter()
                .map(|o| (
                    o.handle,
                    o.object_type,
                    o.map_page_index,
                    o.handle_entry_range.clone(),
                    o.object_range.clone()
                ))
                .collect::<Vec<_>>(),
            [(16, 51, 0, 2..4, 53..88), (44, 19, 0, 4..6, 4..53)]
        );
        let a = &d.object_origins[0];
        let b = &d.object_origins[1];
        let slices = |s: &[PublicLogicalPageSlice]| {
            s.iter()
                .map(|p| {
                    (
                        p.page_id,
                        p.logical_range.clone(),
                        p.page_local_range.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            slices(&a.handle_pages),
            [(21, 2..3, 2..3), (22, 3..4, 0..1)]
        );
        assert_eq!(
            slices(&a.object_pages),
            [(82, 53..60, 45..52), (83, 60..88, 0..28)]
        );
        assert_eq!(
            slices(&b.object_pages),
            [(81, 4..8, 4..8), (82, 8..53, 0..45)]
        );
        assert_eq!(
            d.handle_frames
                .iter()
                .map(|f| (
                    f.map_page_index,
                    f.length.logical_range.clone(),
                    f.checksum.logical_range.clone()
                ))
                .collect::<Vec<_>>(),
            [(0, 0..2, 6..8), (1, 8..10, 10..12)]
        );
        assert_eq!(d.objects_preamble.as_ref().unwrap().logical_range, 0..4);
        assert!(d.unindexed_object_origins.is_empty());
        let strict = read_public_logical_manifest(&proof, f.manifest(), REQUIRE).unwrap();
        assert_eq!(strict.object_origins, d.object_origins);
        assert_eq!(strict.units.units, DwgUnits::Millimetres);
        assert_eq!(strict.objects.selected.layers[&16].name, "墙A");
        assert!(
            matches!(&strict.objects.selected.entities[0].curves[..],[Curve3D::Line{start,end}] if *start==Vec3::new(1.,0.,0.)&&*end==Vec3::new(3.,0.,0.))
        );
        // Role/transport claim order must not determine receipt order.
        let mut roles = f.roles.clone();
        roles.reverse();
        let mut pages = f.claims.clone();
        pages.reverse();
        let manifest = PublicLogicalManifest {
            roles: &roles,
            pages: &pages,
            ..f.manifest()
        };
        assert_eq!(
            read_public_logical_manifest(&proof, manifest, REQUIRE).unwrap(),
            strict
        );
    }
}
#[test]
fn public_manifest_diagnostic_accounts_unprocessed_and_unindexed_without_fake_success() {
    let f = fixture(DwgVersion::R2018, true, false);
    let proof = f.proof();
    let d = inspect_public_logical_manifest(&proof, f.manifest(), REQUIRE).unwrap();
    assert!(!d.is_complete());
    assert_eq!(d.omissions.unprocessed_sections, [99]);
    assert_eq!(
        d.omissions.unclaimed_stored,
        [0..2, f.payload.len() - 1..f.payload.len()]
    );
    assert_eq!(d.omissions.excluded_objects, 1);
    assert_eq!(d.omissions.unindexed_objects_ranges, 1);
    assert_eq!(d.unindexed_object_origins[0].logical_range, 88..91);
    assert_eq!(d.unindexed_object_origins[0].pages[0].page_id, 83);
    let unknown = d.object_origins.last().unwrap();
    assert_eq!(
        (
            unknown.handle,
            unknown.object_type,
            unknown.disposition,
            unknown.object_range.clone()
        ),
        (45, 99, LogicalObjectDisposition::Excluded, 91..100)
    );
    assert_eq!(d.objects.as_ref().unwrap().selected.entities.len(), 1);
    assert!(
        matches!(read_public_logical_manifest(&proof,f.manifest(),REQUIRE),Err(PublicManifestError::Incomplete(x)) if x==d.omissions)
    );
    let rows = &f.roles[..2];
    let unassigned = inspect_public_logical_manifest(
        &proof,
        PublicLogicalManifest {
            roles: rows,
            ..f.manifest()
        },
        REQUIRE,
    )
    .unwrap();
    assert_eq!(unassigned.omissions.unassigned_sections, [99]);
    assert_eq!(unassigned.omissions.unprocessed_sections, [99]);
}
#[test]
fn public_manifest_missing_required_source_claims_do_not_decode() {
    let f = fixture(DwgVersion::R2010, false, true);
    let proof = f.proof(); // CRC intentionally invalid.
    let claims = f
        .claims
        .iter()
        .copied()
        .filter(|p| p.page_id != 21)
        .collect::<Vec<_>>();
    let d = inspect_public_logical_manifest(
        &proof,
        PublicLogicalManifest {
            pages: &claims,
            ..f.manifest()
        },
        REQUIRE,
    )
    .unwrap();
    assert!(d.objects.is_none() && d.handles.is_none() && d.object_origins.is_empty());
    assert_eq!(d.omissions.unbound_pages, [21]);
    assert_eq!(d.omissions.unprocessed_sections, [2, 7]);
    let d = inspect_public_logical_manifest(
        &proof,
        PublicLogicalManifest {
            roles: &f.roles[..1],
            ..f.manifest()
        },
        REQUIRE,
    )
    .unwrap();
    assert_eq!(
        d.omissions.missing_required_roles,
        [PublicLogicalRole::Handles]
    );
    assert!(d.objects.is_none());
    let d = inspect_public_logical_manifest(
        &proof,
        PublicLogicalManifest {
            units: &[],
            ..f.manifest()
        },
        REQUIRE,
    )
    .unwrap();
    assert!(d.omissions.units_missing && d.objects.is_none());
    assert!(matches!(
        inspect_public_logical_manifest(&proof, f.manifest(), REQUIRE),
        Err(PublicManifestError::Objects(
            LogicalDirectoryError::MapChecksum { page: 0 }
        ))
    ));
}
#[test]
fn public_manifest_rejects_contradictions_before_payload() {
    let f = fixture(DwgVersion::R2013, true, true);
    let proof = f.proof();
    let mut roles = f.roles.clone();
    roles[0].source_id = SOURCE + 1;
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                roles: &roles,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::SourceMismatch { .. })
    ));
    roles = f.roles.clone();
    roles.push(roles[0]);
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                roles: &roles,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::DuplicateSectionClaim(7))
    ));
    roles = f.roles.clone();
    roles[2].role = PublicLogicalRole::Handles;
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                roles: &roles,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::DuplicateRole(
            PublicLogicalRole::Handles
        ))
    ));
    let mut pages = f.claims.clone();
    pages[0].section_id = 7;
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                pages: &pages,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::PageSectionMismatch { .. })
    ));
    pages = f.claims.clone();
    pages[0].decoded_len += 1;
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                pages: &pages,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::PageRangeMismatch(_))
    ));
    pages = f.claims.clone();
    pages.push(pages[0]);
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                pages: &pages,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::DuplicatePageClaim(_))
    ));
    let mut units = f.units.clone();
    units[0].source_id = SOURCE + 1;
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                units: &units,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::SourceMismatch { .. })
    ));
    units = f.units.clone();
    units.push(SourcedUnitEvidence {
        source_id: SOURCE,
        evidence: PublicUnitEvidence {
            source_field_id: 114,
            insunits: 6,
        },
    });
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                units: &units,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::Metadata(
            PublicMetadataError::ConflictingDeclarations { .. }
        ))
    ));
    assert!(matches!(
        inspect_public_logical_manifest(
            &proof,
            PublicLogicalManifest {
                version: DwgVersion::R2018,
                ..f.manifest()
            },
            REQUIRE
        ),
        Err(PublicManifestError::VersionMismatch)
    ));
}
#[test]
fn public_manifest_transports_require_clear_proof_and_provenance_budget() {
    let f = fixture(DwgVersion::R2018, false, false);
    assert!(verify_public_dwg_sections(
        f.v,
        PublicSectionAccess::Protected,
        &f.payload,
        &f.sections,
        &f.pages
    )
    .is_err());
    let mut pages = f.pages.clone();
    pages[0].access = PublicSectionAccess::Indeterminate;
    assert!(verify_public_dwg_sections(
        f.v,
        PublicSectionAccess::Plain,
        &f.payload,
        &f.sections,
        &pages
    )
    .is_err());
    let proof = f.proof();
    let s = proof.section(7).unwrap();
    let mut used = MAX_ORIGIN_SLICES;
    assert_eq!(
        span_slices(s, 0..1, &mut used),
        Err(PublicManifestError::ResourceLimit)
    );
    // Even a provider's internally coherent public metadata cannot turn a
    // raw-file signature at the head of a logical Objects role into admission.
    let mut raw = fixture(DwgVersion::R2018, false, false);
    let off = raw.pages.iter().find(|p| p.id == 81).unwrap().stored_offset as usize;
    raw.payload[off..off + 6].copy_from_slice(b"AC1032");
    let proof = raw.proof();
    assert!(matches!(
        inspect_public_logical_manifest(&proof, raw.manifest(), REQUIRE),
        Err(PublicManifestError::Objects(
            LogicalDirectoryError::WholeFileNotSupported
        ))
    ));
}

#[test]
fn public_manifest_preflights_declared_logical_roles_before_any_payload_decode() {
    // The generic transport budget exceeds either logical-role budget. Explicitly
    // unprotected but malformed one-byte compressed page payloads are NOT
    // decoded: the narrower logical-role size bounds must win first.
    // This fixture is not from a drawing or protected page.
    use crate::dwg_native::{MAX_LOGICAL_HANDLES_BYTES, MAX_LOGICAL_OBJECT_BYTES};
    for (handle_len, object_len) in [
        ((MAX_LOGICAL_HANDLES_BYTES + 1) as u64, 1),
        (1, (MAX_LOGICAL_OBJECT_BYTES + 1) as u64),
    ] {
        let sections = [
            PublicSectionRow {
                id: 2,
                decoded_len: handle_len,
            },
            PublicSectionRow {
                id: 7,
                decoded_len: object_len,
            },
        ];
        let roles = [
            PublicSectionRoleClaim {
                source_id: SOURCE,
                section_id: 2,
                role: PublicLogicalRole::Handles,
                decoded_len: handle_len,
            },
            PublicSectionRoleClaim {
                source_id: SOURCE,
                section_id: 7,
                role: PublicLogicalRole::Objects,
                decoded_len: object_len,
            },
        ];
        let mut payload = vec![];
        let mut pages = vec![];
        for s in sections {
            let mut pos = 0;
            // Each supplied public transport page independently respects its
            // 16 MiB decoded cap, while the role as a whole can exceed its
            // stricter Handles/Objects limit.
            while pos < s.decoded_len {
                let size = (s.decoded_len - pos).min(16u64 * 1024 * 1024);
                let offset = payload.len() as u64;
                payload.push(0xff);
                pages.push(PublicPageRow {
                    id: pages.len() as u32 + 1,
                    section: s.id,
                    stored_offset: offset,
                    stored_len: 1,
                    logical_offset: pos,
                    decoded_len: size,
                    access: PublicSectionAccess::Plain,
                    codec: PublicSectionCodec::Ac18Lz77,
                });
                pos += size;
            }
        }
        let claims = pages
            .iter()
            .map(|p| PublicPageOriginClaim {
                source_id: SOURCE,
                section_id: p.section,
                page_id: p.id,
                stored_offset: p.stored_offset,
                stored_len: p.stored_len,
                logical_offset: p.logical_offset,
                decoded_len: p.decoded_len,
            })
            .collect::<Vec<_>>();
        let proof = verify_public_dwg_sections(
            DwgVersion::R2010,
            PublicSectionAccess::Plain,
            &payload,
            &sections,
            &pages,
        )
        .unwrap();
        assert!(matches!(
            inspect_public_logical_manifest(
                &proof,
                PublicLogicalManifest {
                    source_id: SOURCE,
                    version: DwgVersion::R2010,
                    roles: &roles,
                    pages: &claims,
                    units: &[],
                },
                DwgUnitsPolicy::Explicit(DwgUnits::Metres)
            ),
            Err(PublicManifestError::Objects(
                LogicalDirectoryError::ResourceLimit
            ))
        ));
    }
}
