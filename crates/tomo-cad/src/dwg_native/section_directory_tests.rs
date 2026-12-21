use super::*;

const PLAIN: PublicSectionAccess = PublicSectionAccess::Plain;

fn row(id: u32, section: u32, physical: u64, logical: u64, len: u64) -> PublicPageRow {
    PublicPageRow {
        id,
        section,
        stored_offset: physical,
        logical_offset: logical,
        stored_len: len,
        decoded_len: len,
        access: PLAIN,
        codec: PublicSectionCodec::Stored,
    }
}

fn section(id: u32, decoded_len: u64) -> PublicSectionRow {
    PublicSectionRow { id, decoded_len }
}

#[test]
fn section_directory_signature_recognition_is_not_file_admission() {
    for (header, version) in [
        (b"AC1024", DwgVersion::R2010),
        (b"AC1027", DwgVersion::R2013),
        (b"AC1032", DwgVersion::R2018),
    ] {
        let mut b = header.to_vec();
        b.extend_from_slice(&[0xfe, 0x80, 0, 0xff]);
        assert_eq!(identify_public_dwg_header(header), Ok(version));
        assert_eq!(identify_public_dwg_header(&b), Ok(version));
        assert!(matches!(
            identify_public_dwg_header(&header[..5]),
            Err(DwgNativeError::Malformed(_))
        ));
    }
    assert_eq!(
        identify_public_dwg_header(b"AC1021unknown"),
        Err(DwgNativeError::UnsupportedVersion)
    );
}

#[test]
fn section_directory_public_metadata_orders_sections_and_borrows_pages() {
    let payload = b"xy__z___123456";
    let sections = [section(20, 6), section(10, 3)];
    let pages = [
        row(106, 20, 11, 3, 3),
        row(7, 10, 4, 2, 1),
        row(104, 20, 8, 0, 3),
        row(6, 10, 0, 0, 2),
    ];
    let result =
        verify_public_dwg_sections(DwgVersion::R2018, PLAIN, payload, &sections, &pages).unwrap();
    assert_eq!(result.version(), DwgVersion::R2018);
    assert_eq!(
        result
            .sections()
            .iter()
            .map(VerifiedPublicSection::id)
            .collect::<Vec<_>>(),
        vec![10, 20]
    );
    let s = result.section(10).unwrap();
    assert_eq!(s.decoded_len(), 3);
    assert_eq!(
        s.pages()
            .iter()
            .map(VerifiedPublicPage::id)
            .collect::<Vec<_>>(),
        vec![6, 7]
    );
    assert_eq!(s.pages()[1].stored_range(), 4..5);
    assert_eq!(s.pages()[1].logical_range(), 2..3);
    assert_eq!(s.pages()[1].bytes(), b"z");
    assert_eq!(s.pages()[1].bytes().as_ptr(), payload[4..5].as_ptr());
    assert_eq!(s.pages()[1].codec(), PublicSectionCodec::Stored);
    assert!(result.section(11).is_none());
}

#[test]
fn section_directory_codec_is_only_an_explicit_handoff() {
    let mut encoded = row(8, 1, 1, 0, 2);
    encoded.decoded_len = 20;
    encoded.codec = PublicSectionCodec::Ac18Lz77;
    let approved = verify_public_dwg_sections(
        DwgVersion::R2010,
        PLAIN,
        b"_xy_",
        &[section(1, 20)],
        &[encoded],
    )
    .unwrap();
    let page = &approved.section(1).unwrap().pages()[0];
    assert_eq!(page.codec(), PublicSectionCodec::Ac18Lz77);
    assert_eq!(page.bytes(), b"xy");
    assert_eq!(page.decoded_len(), 20);
}

#[test]
fn section_directory_protection_and_unknown_codec_fail_closed() {
    let mut bad = row(1, 2, u64::MAX, 0, 1);
    for access in [
        PublicSectionAccess::Protected,
        PublicSectionAccess::Indeterminate,
    ] {
        assert!(matches!(
            verify_public_dwg_sections(DwgVersion::R2010, access, b"", &[], &[],),
            Err(DwgNativeError::Unsupported(_))
        ));
        bad.access = access;
        assert!(matches!(
            verify_public_dwg_sections(DwgVersion::R2010, PLAIN, b"x", &[section(2, 1)], &[bad],),
            Err(DwgNativeError::Unsupported(_))
        ));
    }
    bad.access = PLAIN;
    bad.codec = PublicSectionCodec::Other;
    assert!(matches!(
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, b"x", &[section(2, 1)], &[bad],),
        Err(DwgNativeError::Unsupported(_))
    ));
}

#[test]
fn section_directory_refuses_bad_identity_coverage_aliases_and_lengths() {
    let sections = [section(1, 4)];
    let base = [row(3, 1, 0, 0, 2), row(4, 1, 2, 2, 2)];
    let verify = |s: &[PublicSectionRow], p: &[PublicPageRow]| {
        verify_public_dwg_sections(DwgVersion::R2013, PLAIN, b"abcd", s, p)
    };
    let malformed = |s: &[PublicSectionRow], p: &[PublicPageRow]| {
        assert!(matches!(verify(s, p), Err(DwgNativeError::Malformed(_))));
    };
    assert!(verify(&sections, &base).is_ok());
    malformed(&[section(1, 2), section(1, 2)], &base);
    malformed(&sections, &[base[0], PublicPageRow { id: 3, ..base[1] }]);
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                section: 9,
                ..base[1]
            },
        ],
    );
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                stored_offset: 1,
                ..base[1]
            },
        ],
    );
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                logical_offset: 1,
                ..base[1]
            },
        ],
    );
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                logical_offset: 3,
                ..base[1]
            },
        ],
    );
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                stored_offset: 3,
                ..base[1]
            },
        ],
    );
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                decoded_len: 1,
                ..base[1]
            },
        ],
    );
    malformed(&sections, &base[..1]);
    malformed(
        &sections,
        &[
            base[0],
            PublicPageRow {
                stored_len: 0,
                ..base[1]
            },
        ],
    );
    malformed(&[section(1, 0)], &base);
    assert!(verify(
        &sections,
        &[
            base[0],
            PublicPageRow {
                stored_offset: u64::MAX,
                ..base[1]
            }
        ]
    )
    .is_err());
}

#[test]
fn section_directory_enforces_platform_independent_caps_without_large_payload_allocations() {
    let payload = b"x";
    let too_many_pages = vec![row(1, 1, 0, 0, 1); MAX_PAGES + 1];
    let verify = |s: &[PublicSectionRow], p: &[PublicPageRow]| {
        verify_public_dwg_sections(DwgVersion::R2013, PLAIN, payload, s, p)
    };
    assert_eq!(
        verify(&[section(1, 1)], &too_many_pages),
        Err(DwgNativeError::ResourceLimit)
    );
    assert_eq!(
        verify(
            &[section(1, MAX_DECODED_BYTES as u64), section(2, 1)],
            &[row(1, 1, 0, 0, 1)]
        ),
        Err(DwgNativeError::ResourceLimit)
    );
    assert_eq!(
        verify(
            &[section(1, 1)],
            &[row(1, 1, 0, 0, MAX_PAGE_BYTES as u64 + 1)]
        ),
        Err(DwgNativeError::ResourceLimit)
    );
}

// A deliberately public test packet, not a DWG container or an access claim.
// HEAD is physically after TAIL, separated by bytes which are not LZ input.
const CLEAR_PACKET: &[u8] = b"\x01TAIL\x11--\x01HEAD\x11";

fn clear_pages() -> [PublicPageRow; 2] {
    [row(90, 1, 0, 4, 6), row(10, 1, 8, 0, 6)].map(|mut page| {
        page.decoded_len = 4;
        page.codec = PublicSectionCodec::Ac18Lz77;
        page
    })
}

// Test adapter only. Insist on complete verified metadata (whole batch),
// then decode exact individual slices, then return one logical section.
// No production registration or raw DWG decoding path is introduced here.
fn collect_public_lz_section(
    sections: &[PublicSectionRow],
    pages: &[PublicPageRow],
    mut on_decode: impl FnMut(),
) -> R<Vec<u8>> {
    use super::super::section_lz::decompress_ac18_segment;
    let directory =
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, CLEAR_PACKET, sections, pages)?;
    let section = directory
        .section(1)
        .ok_or(DwgNativeError::Malformed("test section missing"))?;
    let mut joined = Vec::with_capacity(section.decoded_len());
    for page in section.pages() {
        on_decode();
        assert_eq!(page.codec(), PublicSectionCodec::Ac18Lz77);
        let bytes = decompress_ac18_segment(page.bytes(), page.decoded_len())
            .map_err(|_| DwgNativeError::Malformed("clear DWG page decode failed"))?;
        assert_eq!(joined.len(), page.logical_range().start);
        joined.extend_from_slice(&bytes);
        assert_eq!(joined.len(), page.logical_range().end);
    }
    Ok(joined)
}

#[test]
fn section_directory_lz_composition_decodes_logical_order_not_physical_order() {
    let mut calls = 0;
    let pages = clear_pages();
    let directory = verify_public_dwg_sections(
        DwgVersion::R2010,
        PLAIN,
        CLEAR_PACKET,
        &[section(1, 8)],
        &pages,
    )
    .unwrap();
    let p = directory.section(1).unwrap().pages();
    assert_eq!((p[0].id(), p[1].id()), (10, 90));
    assert_eq!((p[0].stored_range(), p[1].stored_range()), (8..14, 0..6));
    assert_eq!((p[0].logical_range(), p[1].logical_range()), (0..4, 4..8));
    let actual = collect_public_lz_section(&[section(1, 8)], &pages, || calls += 1).unwrap();
    assert_eq!(actual, b"HEADTAIL");
    assert_eq!(calls, 2);
}

#[test]
fn section_directory_lz_composition_refuses_partial_or_unverified_packets_before_decode() {
    let pages = clear_pages();
    let sections = [section(1, 8)];
    let mut calls = 0;
    for half in [&pages[..1], &pages[1..]] {
        assert!(matches!(
            collect_public_lz_section(&sections, half, || calls += 1),
            Err(DwgNativeError::Malformed(_))
        ));
    }
    for access in [
        PublicSectionAccess::Protected,
        PublicSectionAccess::Indeterminate,
    ] {
        // The first page is valid and plainly declared; the second page
        // prevents an all-or-nothing read regardless of its logical order.
        let mixed = [pages[0], PublicPageRow { access, ..pages[1] }];
        assert!(matches!(
            collect_public_lz_section(&sections, &mixed, || calls += 1),
            Err(DwgNativeError::Unsupported(_))
        ));
    }
    assert_eq!(calls, 0);
}

#[test]
fn section_directory_lz_composition_charges_total_before_any_output() {
    let mut calls = 0;
    // One valid small section in the same clear packet must never escape if
    // a second section would exceed the aggregate output ceiling. Only the
    // metadata carries the large declared count; no large buffer is built.
    let sections = [section(1, 8), section(2, MAX_DECODED_BYTES as u64)];
    assert_eq!(
        collect_public_lz_section(&sections, &clear_pages(), || calls += 1),
        Err(DwgNativeError::ResourceLimit)
    );
    assert_eq!(calls, 0);
}

// Synthetic plain AC1024 logical object records; authored independently
// from the reader (layer "结构", analytic circle, opaque unknown type).
// No raw DWG container, private header, protected bytes, or decoder for one.
const BRIDGE_LAYER: &[u8] = &[
    0x1e, 0x00, 0x4e, 0x0c, 0xc0, 0x44, 0x2b, 0x1e, 0x00, 0x68, 0x38, 0x0e, 0x00, 0x01, 0x86, 0x00,
    0x81, 0x69, 0xbf, 0x42, 0x33, 0x95, 0x00, 0x50, 0x40, 0x94, 0x14, 0x43, 0xd4, 0x47, 0x54, 0x45,
    0x80, 0x8c, 0x18,
];
const BRIDGE_CIRCLE: &[u8] = &[
    0x34, 0x00, 0x14, 0x04, 0x80, 0x4b, 0x65, 0x70, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xc0, 0xfc,
    0x00, 0x01, 0x0e, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x02, 0x04, 0x7a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x20, 0x3f, 0xa0, 0x65, 0x11, 0x00, 0xd2, 0x60,
];
const BRIDGE_EXCLUDED: &[u8] = &[0x04, 0x00, 0x06, 0x18, 0xc0, 0x4f, 0x80, 0x3f, 0x00];
const BRIDGE_HANDLES: &[u8] = &[
    0x00, 0x06, 0x10, 0x04, 0x1d, 0x23, 0x48, 0x95, 0x00, 0x02, 0x01, 0xd0,
];
const BRIDGE_HANDLES_BAD_OFFSET: &[u8] = &[
    0x00, 0x07, 0x10, 0x04, 0x1d, 0xdc, 0x00, 0x4e, 0xc8, 0x00, 0x02, 0x01, 0xd0,
];
const BRIDGE_HANDLES_EXCLUDED: &[u8] = &[
    0x00, 0x08, 0x10, 0x04, 0x1d, 0x23, 0x11, 0x39, 0xe4, 0x4c, 0x00, 0x02, 0x01, 0xd0,
];

const BRIDGE_ROLES: super::super::PublicDwgObjectSections = super::super::PublicDwgObjectSections {
    handles: 20,
    objects: 70,
    source_insunits: Some(4),
};

fn bridge_fixture(
    handles: &[u8],
    include_excluded: bool,
) -> (Vec<u8>, [PublicSectionRow; 2], [PublicPageRow; 3]) {
    // Physical: Objects suffix (clear, stored), Handles (clear, stored),
    // then the first eight Objects bytes in an explicit AC18 literal run.
    // Logical: four-byte documented Objects preamble, layer, circle, and
    // optionally one unknown framed record. No role is inferred from IDs.
    let mut logical_objects = [b"\xca\x0d\0\0".as_slice(), BRIDGE_LAYER, BRIDGE_CIRCLE].concat();
    if include_excluded {
        logical_objects.extend_from_slice(BRIDGE_EXCLUDED);
    }
    let first = 8usize;
    let mut clear = logical_objects[first..].to_vec();
    let tail_len = clear.len() as u64;
    clear.extend_from_slice(handles);
    let head_off = clear.len() as u64;
    clear.push(5); // public AC18 run of 8 literal bytes
    clear.extend_from_slice(&logical_objects[..first]);
    clear.push(0x11);
    let stored = row(51, BRIDGE_ROLES.objects, 0, first as u64, tail_len);
    let h = row(9, BRIDGE_ROLES.handles, tail_len, 0, handles.len() as u64);
    let compressed = PublicPageRow {
        id: 18,
        section: BRIDGE_ROLES.objects,
        stored_offset: head_off,
        stored_len: first as u64 + 2,
        logical_offset: 0,
        decoded_len: first as u64,
        access: PLAIN,
        codec: PublicSectionCodec::Ac18Lz77,
    };
    (
        clear,
        [
            section(BRIDGE_ROLES.objects, logical_objects.len() as u64),
            section(BRIDGE_ROLES.handles, handles.len() as u64),
        ],
        [stored, h, compressed],
    )
}

#[test]
fn section_directory_object_bridge_preserves_layer_circle_and_units() {
    use super::super::object_directory::DwgUnitsPolicy;
    use super::super::{
        inspect_verified_public_dwg_objects, read_verified_public_dwg_objects, DwgUnits,
    };
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::Curve3D;
    let (clear, sections, pages) = bridge_fixture(BRIDGE_HANDLES, false);
    let d =
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, &clear, &sections, &pages).unwrap();
    let objects = d.section(BRIDGE_ROLES.objects).unwrap();
    assert_eq!(
        objects
            .pages()
            .iter()
            .map(VerifiedPublicPage::id)
            .collect::<Vec<_>>(),
        [18, 51]
    );
    let strict =
        read_verified_public_dwg_objects(&d, BRIDGE_ROLES, DwgUnitsPolicy::RequireInsunits)
            .unwrap();
    let diagnostic =
        inspect_verified_public_dwg_objects(&d, BRIDGE_ROLES, DwgUnitsPolicy::RequireInsunits)
            .unwrap();
    assert_eq!(strict.source_insunits, Some(4));
    assert_eq!(strict.selected.version, DwgVersion::R2010);
    assert_eq!(strict.selected.source_units, DwgUnits::Millimetres);
    assert_eq!(strict.selected.layers.len(), 1);
    assert_eq!(strict.selected.layers[&16].name, "结构");
    assert_eq!(
        strict
            .objects
            .iter()
            .map(|o| (o.handle, o.object_type, o.byte_range.start))
            .collect::<Vec<_>>(),
        [(16, 51, 4), (45, 18, 4 + BRIDGE_LAYER.len())]
    );
    assert_eq!(strict.selected.entities.len(), 1);
    assert!(
        matches!(&strict.selected.entities[0].curves[..], [Curve3D::Circle{frame,radius}]
        if frame.origin==Vec3::new(0.,1.,0.) && *radius==0.5)
    );
    assert_eq!(strict.objects, diagnostic.objects);
    assert_eq!(strict.selected, diagnostic.selected);
    assert_eq!(strict.source_insunits, diagnostic.source_insunits);
    assert!(diagnostic.excluded.is_empty() && diagnostic.unindexed.is_empty());
}

#[test]
fn section_directory_object_bridge_roles_offsets_and_conflicting_units_refuse_both_modes() {
    use super::super::object_directory::{DwgUnitsPolicy, LogicalDirectoryError};
    use super::super::{
        inspect_verified_public_dwg_objects, read_verified_public_dwg_objects, DwgUnits,
        PublicDwgObjectSections,
    };
    let (clear, sections, mut pages) = bridge_fixture(BRIDGE_HANDLES, false);
    let verified =
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, &clear, &sections, &pages).unwrap();
    for (roles, policy, expected) in [
        (
            PublicDwgObjectSections {
                handles: BRIDGE_ROLES.objects,
                ..BRIDGE_ROLES
            },
            DwgUnitsPolicy::RequireInsunits,
            LogicalDirectoryError::Malformed("DWG section roles cannot alias"),
        ),
        (
            PublicDwgObjectSections {
                handles: 999,
                ..BRIDGE_ROLES
            },
            DwgUnitsPolicy::RequireInsunits,
            LogicalDirectoryError::Malformed("missing public DWG Handles section"),
        ),
        (
            PublicDwgObjectSections {
                objects: 999,
                ..BRIDGE_ROLES
            },
            DwgUnitsPolicy::RequireInsunits,
            LogicalDirectoryError::Malformed("missing public DWG Objects section"),
        ),
        (
            BRIDGE_ROLES,
            DwgUnitsPolicy::Explicit(DwgUnits::Metres),
            LogicalDirectoryError::ConflictingInsunits {
                declared: 4,
                explicit: DwgUnits::Metres,
            },
        ),
    ] {
        assert_eq!(
            read_verified_public_dwg_objects(&verified, roles, policy).unwrap_err(),
            expected
        );
        assert_eq!(
            inspect_verified_public_dwg_objects(&verified, roles, policy).unwrap_err(),
            expected
        );
    }
    // Page-level logical discontinuity before either public object entry can
    // be called: the directory proof cannot be constructed.
    pages[0].logical_offset -= 1;
    assert!(matches!(
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, &clear, &sections, &pages),
        Err(DwgNativeError::Malformed(
            "noncontiguous logical DWG section"
        ))
    ));

    // A clear, checksum-correct handle map using the exact section end as
    // an object offset does reach the actual public object entry and fails.
    let (clear, sections, pages) = bridge_fixture(BRIDGE_HANDLES_BAD_OFFSET, false);
    let d =
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, &clear, &sections, &pages).unwrap();
    let expected = LogicalDirectoryError::Malformed("object map address outside logical Objects");
    assert_eq!(
        read_verified_public_dwg_objects(&d, BRIDGE_ROLES, DwgUnitsPolicy::RequireInsunits)
            .unwrap_err(),
        expected
    );
    assert_eq!(
        inspect_verified_public_dwg_objects(&d, BRIDGE_ROLES, DwgUnitsPolicy::RequireInsunits)
            .unwrap_err(),
        expected
    );
}

#[test]
fn section_directory_object_bridge_reports_unknown_without_partial_strict_read() {
    use super::super::object_directory::{DwgUnitsPolicy, LogicalDirectoryError};
    use super::super::{inspect_verified_public_dwg_objects, read_verified_public_dwg_objects};
    let (clear, sections, pages) = bridge_fixture(BRIDGE_HANDLES_EXCLUDED, true);
    let d =
        verify_public_dwg_sections(DwgVersion::R2010, PLAIN, &clear, &sections, &pages).unwrap();
    let diagnostic =
        inspect_verified_public_dwg_objects(&d, BRIDGE_ROLES, DwgUnitsPolicy::RequireInsunits)
            .unwrap();
    assert_eq!(diagnostic.objects.len(), 3);
    assert_eq!(diagnostic.selected.entities.len(), 1);
    assert_eq!(diagnostic.selected.layers.len(), 1);
    assert!(diagnostic.unindexed.is_empty());
    let [excluded] = diagnostic.excluded.as_slice() else {
        panic!("expected one diagnostic exclusion");
    };
    let start = 4 + BRIDGE_LAYER.len() + BRIDGE_CIRCLE.len();
    assert_eq!(
        (
            excluded.handle,
            excluded.object_type,
            excluded.byte_range.clone()
        ),
        (62, 99, start..start + BRIDGE_EXCLUDED.len())
    );
    assert!(excluded.reason.contains("unsupported"));
    assert_eq!(
        read_verified_public_dwg_objects(&d, BRIDGE_ROLES, DwgUnitsPolicy::RequireInsunits)
            .unwrap_err(),
        LogicalDirectoryError::Incomplete {
            excluded: 1,
            unindexed: 0
        }
    );
}

#[test]
fn section_directory_accounts_for_every_unclaimed_byte_without_inspecting_contents() {
    let sections = [section(17, 4), section(9, 1)];
    // Physical, logical and declaration order all differ. Adjacent pages
    // leave no gap; leading, interior and trailing bytes all do.
    let pages = [
        row(20, 17, 5, 0, 2),
        row(10, 17, 1, 2, 2),
        row(5, 9, 7, 0, 1),
    ];
    for bytes in [b"xAB??CDExx", b"zAB!!CDEyy"] {
        let a =
            verify_public_dwg_sections(DwgVersion::R2013, PLAIN, bytes, &sections, &pages).unwrap();
        assert_eq!(a.unclaimed_stored_ranges(), &[0..1, 3..5, 8..10]);
        assert_eq!(
            a.require_packed_payload(),
            Err(DwgNativeError::Malformed(
                "unclaimed bytes in packed public DWG payload"
            ))
        );
        let b = verify_public_dwg_sections(
            DwgVersion::R2013,
            PLAIN,
            bytes,
            &[sections[1], sections[0]],
            &[pages[2], pages[0], pages[1]],
        )
        .unwrap();
        assert_eq!(a, b);
    }
}

#[test]
fn section_directory_certifies_packed_payload_independent_of_page_order() {
    let s = [section(17, 4), section(9, 1)];
    let p = [
        row(20, 17, 2, 0, 2),
        row(5, 9, 4, 0, 1),
        row(10, 17, 0, 2, 2),
    ];
    let a = verify_public_dwg_sections(DwgVersion::R2018, PLAIN, b"ABCDE", &s, &p).unwrap();
    assert!(a.unclaimed_stored_ranges().is_empty());
    assert_eq!(a.require_packed_payload(), Ok(()));
}

#[test]
fn raw_signature_rejected_before_any_public_range_is_borrowed() {
    let sections = [section(1, 6)];
    let mut pages = [row(1, 1, 0, 0, 6)];
    for bytes in [b"AC1024", b"AC1027", b"AC1032", b"AC1021", b"AC9999"] {
        assert_eq!(
            verify_public_dwg_sections(DwgVersion::R2018, PLAIN, bytes, &sections, &pages),
            Err(DwgNativeError::WholeFileNotSupported)
        );
    }
    for access in [
        PublicSectionAccess::Protected,
        PublicSectionAccess::Indeterminate,
    ] {
        let expected = access.require_plain().unwrap_err();
        assert_eq!(
            verify_public_dwg_sections(DwgVersion::R2018, access, b"AC1032", &sections, &pages),
            Err(expected.clone())
        );
        pages[0].access = access;
        assert_eq!(
            verify_public_dwg_sections(DwgVersion::R2018, PLAIN, b"AC1032", &sections, &pages),
            Err(expected)
        );
        pages[0].access = PLAIN;
    }
    // Every access assertion precedes even codec/range checks and
    // the outer signature guard; an early unknown codec must not mask
    // a later explicitly protected or unverified page.
    let mut blocked = [row(1, 1, 0, 0, 3), row(2, 1, 3, 3, 3)];
    blocked[0].codec = PublicSectionCodec::Other;
    for access in [
        PublicSectionAccess::Protected,
        PublicSectionAccess::Indeterminate,
    ] {
        blocked[1].access = access;
        assert_eq!(
            verify_public_dwg_sections(DwgVersion::R2018, PLAIN, b"AC1032", &sections, &blocked),
            Err(access.require_plain().unwrap_err())
        );
    }
    assert_eq!(
        identify_public_dwg_header(b"AC9999"),
        Err(DwgNativeError::UnsupportedVersion)
    );
    // A short prefix alone cannot certify a file type and does not make
    // malformed page lengths valid. A clear asserted ordinary six-byte
    // payload still uses the existing logical-transport path.
    assert!(matches!(
        identify_public_dwg_header(b"AC102"),
        Err(DwgNativeError::Malformed(_))
    ));
    assert!(matches!(
        verify_public_dwg_sections(DwgVersion::R2018, PLAIN, b"AC102", &sections, &pages),
        Err(DwgNativeError::Malformed(_))
    ));
    assert!(verify_public_dwg_sections(
        DwgVersion::R2018,
        PLAIN,
        b"ordinary",
        &[section(1, 8)],
        &[row(1, 1, 0, 0, 8)]
    )
    .is_ok());
}

#[test]
fn self_authored_writer_candidates_header_only_refusal() {
    // Six-byte snapshots from self-authored ordinary-writer candidates.
    // They give no evidence about access or internal layout. In the
    // independent acquisition test we can additionally read the exact six
    // bytes from the authorized writer artifacts, never their contents.
    use std::io::Read;
    let candidates = [
        ("AC1024", DwgVersion::R2010, b"AC1024"),
        ("AC1027", DwgVersion::R2013, b"AC1027"),
        ("AC1032", DwgVersion::R2018, b"AC1032"),
    ];
    let source = std::env::var_os("TOMO_PUBLIC_WRITER_HEADER_DIR");
    for (code, v, snapshot) in candidates {
        if let Some(dir) = &source {
            let mut bytes = [0u8; 6];
            std::fs::File::open(std::path::Path::new(dir).join(format!("g2-public-{code}.dwg")))
                .unwrap()
                .read_exact(&mut bytes)
                .unwrap();
            assert_eq!(&bytes, snapshot);
        }
        assert_eq!(identify_public_dwg_header(snapshot), Ok(v));
        assert_eq!(
            verify_public_dwg_sections(v, PLAIN, snapshot, &[section(1, 6)], &[row(1, 1, 0, 0, 6)]),
            Err(DwgNativeError::WholeFileNotSupported)
        );
    }
}
