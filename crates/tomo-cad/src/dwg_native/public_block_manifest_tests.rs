//! Independent synthetic already-plain logical fixture. Native BLOCK_HEADER,
//! CONTROL, BLOCK and ENDBLK records are identity-only; never raw drawing
//! bytes or actual decoded header fields.
use super::*;
use crate::dwg_native::{
    public_blocks::{
        header_evidence::{BlockRecordRole, SuppliedBlockProfile},
        StaticBlockDefinition,
    },
    public_manifest::{PublicPageOriginClaim, PublicSectionRoleClaim, SourcedUnitEvidence},
    public_metadata::PublicUnitEvidence,
    section_directory::{
        verify_public_dwg_sections, PublicPageRow, PublicSectionAccess, PublicSectionCodec,
        PublicSectionRow,
    },
    DwgVersion,
};

const SOURCE: u64 = 77;
const LAYER: &[u8] = &[
    0x1e, 0, 0x4d, 0x0c, 0xc0, 0x44, 0x2a, 0x8f, 0, 0x34, 0x1c, 7, 0, 0, 0xc3, 0, 0x40, 0xa6, 0x56,
    0x10, 0x40, 0x0a, 0x80, 0x28, 0x20, 0x4a, 0x0a, 0x21, 0xea, 0x23, 0xaa, 0x22, 0xc0, 0xfc, 0x2d,
];
const LINE: &[u8] = &[
    0x2c, 0, 0x16, 4, 0xc0, 0x4b, 0x25, 0x58, 0, 0, 0, 0, 0, 1, 0xe0, 0x7e, 0, 0, 0x87, 0x60, 0, 0,
    0, 0, 8, 0x11, 0xe8, 0x18, 0, 0, 0, 0, 3, 0x85, 0x3a, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0x94, 0x44, 0,
    0x5c, 0xa9,
];
const ROOT_INSERT:&str="3f002001c050255a00008740000000000000440000000000000023010000000000003c2ff0000000000000040c0000000000004100000000000000e03fa451105130b0d3";
const SCOPE: [u64; 6] = [80, 1, 64, 16, 81, 48];

fn crc(bytes: &[u8]) -> u16 {
    // Independent ordinary logical-record CRC recurrence for this synthetic test.
    let mut x = 0xc0c1u16;
    for &b in bytes {
        for i in 0..8 {
            x = (x >> 1) ^ (((x ^ u16::from((b >> i) & 1)) & 1) * 0xa001);
        }
    }
    x
}
fn page(out: &mut Vec<u8>, rows: &[u8]) {
    let start = out.len();
    out.extend(((rows.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(rows);
    let c = crc(&out[start..]);
    out.extend(c.to_be_bytes());
}
fn identity(t: u8, h: u8) -> Vec<u8> {
    // Minimal test-side native record identity framing, not valid semantic
    // BLOCK_HEADER payload. This scope admits only the actual type/handle.
    let mut bits = Vec::new();
    for (n, v) in [(2, 0u8), (8, t), (8, 1), (8, h)] {
        for i in (0..n).rev() {
            bits.push((v >> i) & 1);
        }
    }
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let body = bits
        .chunks(8)
        .map(|s| s.iter().fold(0u8, |a, b| a * 2 + b))
        .collect::<Vec<_>>();
    let mut out = (body.len() as u16).to_le_bytes().to_vec();
    out.push(6);
    out.extend(body);
    out.extend(crc(&out).to_le_bytes());
    out
}
fn insert() -> Vec<u8> {
    ROOT_INSERT
        .as_bytes()
        .chunks_exact(2)
        .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
        .collect()
}
fn offset(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 0x3f {
        out.push(((n & 0x7f) as u8) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}
struct Fixture {
    bytes: Vec<u8>,
    sections: Vec<PublicSectionRow>,
    pages: Vec<PublicPageRow>,
    claims: Vec<PublicPageOriginClaim>,
    roles: Vec<PublicSectionRoleClaim>,
    units: Vec<SourcedUnitEvidence>,
    header: SuppliedBlockHeader,
}
impl Fixture {
    fn proof(&self) -> VerifiedPublicDwgSections<'_> {
        verify_public_dwg_sections(
            DwgVersion::R2018,
            PublicSectionAccess::Plain,
            &self.bytes,
            &self.sections,
            &self.pages,
        )
        .unwrap()
    }
    fn manifest(&self) -> PublicLogicalManifest<'_> {
        PublicLogicalManifest {
            source_id: SOURCE,
            version: DwgVersion::R2018,
            roles: &self.roles,
            pages: &self.claims,
            units: &self.units,
        }
    }
}
fn fixture() -> Fixture {
    let records = [
        (1, identity(48, 1)),
        (16, LAYER.to_vec()),
        (44, LINE.to_vec()),
        (48, identity(49, 48)),
        (64, insert()),
        (80, identity(4, 80)),
        (81, identity(5, 81)),
    ];
    let mut handles = Vec::new();
    let mut objects = vec![0xca, 0x0d, 0, 0];
    let mut split = 0;
    // One checked logical Handles frame per fixture entry, so each
    // handle/offset accumulator begins afresh inside the ordinary map.
    for (h, bytes) in records {
        let mut row = vec![h as u8];
        row.extend(offset(objects.len()));
        page(&mut handles, &row);
        if h == 64 {
            split = objects.len() + bytes.len() / 2;
        }
        objects.extend_from_slice(&bytes);
    }
    page(&mut handles, &[]);
    let mut payload = Vec::new();
    let mut pages = Vec::new();
    for (id, section, logical, bytes) in [
        (31, 7, split, &objects[split..]),
        (21, 2, 0, handles.as_slice()),
        (30, 7, 0, &objects[..split]),
    ] {
        let stored = payload.len();
        payload.extend_from_slice(bytes);
        pages.push(PublicPageRow {
            id,
            section,
            stored_offset: stored as u64,
            stored_len: bytes.len() as u64,
            logical_offset: logical as u64,
            decoded_len: bytes.len() as u64,
            access: PublicSectionAccess::Plain,
            codec: PublicSectionCodec::Stored,
        });
    }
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
    let roles = vec![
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
    let units = vec![SourcedUnitEvidence {
        source_id: SOURCE,
        evidence: PublicUnitEvidence {
            source_field_id: 1,
            insunits: 4,
        },
    }];
    let header = SuppliedBlockHeader {
        source_id: SOURCE,
        field_evidence_id: 101,
        profile: SuppliedBlockProfile::StaticLocal,
        definition: StaticBlockDefinition {
            handle: 48,
            name: "Test local component".into(),
            base_point: [0., 0., 0.],
        },
        block_control: 1,
        block_begin: 80,
        block_end: 81,
        ordered_members: vec![],
        insert_backlinks: vec![64],
        block_local_units: Some(6),
    };
    Fixture {
        bytes: payload,
        sections,
        pages,
        claims,
        roles,
        units,
        header,
    }
}

#[test]
fn manifest_block_scope_uses_actual_source_bound_objects_across_public_pages() {
    let f = fixture();
    let proof = f.proof();
    let result = inspect_manifest_bound_block_metadata(
        &proof,
        f.manifest(),
        DwgUnitsPolicy::RequireInsunits,
        &SCOPE,
        &[f.header.clone()],
    )
    .unwrap();
    assert!(result.is_scoped_reference_subgraph_reconciled());
    assert!(!result.manifest.is_complete()); // document-level objects still excluded
    assert_eq!(result.selected_handles, [1, 16, 48, 64, 80, 81]);
    assert_eq!(result.unselected_handles, [44]); // ordinary exact LINE is deliberately unselected
    assert_eq!(result.blocks.receipts.len(), 6);
    assert_eq!(result.manifest.omissions.excluded_objects, 5);
    let origin = result
        .manifest
        .object_origins
        .iter()
        .find(|o| o.handle == 64)
        .unwrap();
    assert_eq!(origin.object_type, 7);
    assert_eq!(
        origin
            .object_pages
            .iter()
            .map(|p| p.page_id)
            .collect::<Vec<_>>(),
        [30, 31]
    );
    assert_eq!(
        result
            .blocks
            .receipts
            .iter()
            .find(|r| r.handle == 64)
            .unwrap()
            .role,
        BlockRecordRole::DecodedStaticInsert
    );
    let graph = result.blocks.reference_graph.as_ref().unwrap();
    assert_eq!(
        (
            graph.references[&64].block_header,
            graph.references[&64].layer
        ),
        (48, 16)
    );
    assert_eq!(
        result.blocks.supplied_headers[&48].block_local_units,
        Some(6)
    );
    assert_eq!(
        result.manifest.objects.as_ref().unwrap().source_insunits,
        Some(4)
    );
    assert_eq!(
        result
            .manifest
            .objects
            .as_ref()
            .unwrap()
            .selected
            .entities
            .len(),
        1
    );
    // Reversed scope ordering does not change the preserved handle receipt.
    let mut rev = SCOPE;
    rev.reverse();
    assert_eq!(
        result,
        inspect_manifest_bound_block_metadata(
            &proof,
            f.manifest(),
            DwgUnitsPolicy::RequireInsunits,
            &rev,
            &[f.header.clone()]
        )
        .unwrap()
    );
}

#[test]
fn manifest_block_scope_rejects_unknown_duplicate_foreign_and_missing_dependencies() {
    let f = fixture();
    let proof = f.proof();
    let run = |scope: &[u64], h: &SuppliedBlockHeader| {
        inspect_manifest_bound_block_metadata(
            &proof,
            f.manifest(),
            DwgUnitsPolicy::RequireInsunits,
            scope,
            std::slice::from_ref(h),
        )
    };
    assert!(matches!(
        run(&[1, 1], &f.header),
        Err(ManifestBlockError::DuplicateScopeHandle(1))
    ));
    assert!(matches!(
        run(&[1, 99], &f.header),
        Err(ManifestBlockError::UnknownScopeHandle(99))
    ));
    assert!(matches!(
        run(&[1, 48, 64, 80, 81], &f.header),
        Err(ManifestBlockError::Blocks(_))
    )); // omitted actual INSERT layer
    let mut foreign = f.header.clone();
    foreign.source_id += 1;
    assert!(matches!(
        run(&SCOPE, &foreign),
        Err(ManifestBlockError::Blocks(_))
    ));
}

#[test]
fn manifest_block_scope_no_admission_if_actual_object_page_unbound() {
    let f = fixture();
    let proof = f.proof();
    let claims = f
        .claims
        .iter()
        .filter(|p| p.page_id != 31)
        .copied()
        .collect::<Vec<_>>();
    let partial = PublicLogicalManifest {
        pages: &claims,
        ..f.manifest()
    };
    let Err(ManifestBlockError::DirectoryUnavailable(omissions)) =
        inspect_manifest_bound_block_metadata(
            &proof,
            partial,
            DwgUnitsPolicy::RequireInsunits,
            &SCOPE,
            &[f.header.clone()],
        )
    else {
        panic!("unbound source page must forbid block scope")
    };
    assert_eq!(omissions.unbound_pages, [31]);
    assert_eq!(omissions.unprocessed_sections, [2, 7]);
}
