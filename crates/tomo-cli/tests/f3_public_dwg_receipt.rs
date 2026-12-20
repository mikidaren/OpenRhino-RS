//! Exercise the public receipt with the CLI's existing JSON serializer.
//! Fixtures are the authored, already-clear E1 logical record literals;
//! never a raw DWG file, private drawing, or protected transport.
use serde_json::{json, Value};
use tomo_cad::dwg_native::{
    object_directory::{DwgUnitsPolicy, LogicalDirectoryError},
    public_manifest::{
        PublicLogicalManifest, PublicLogicalRole, PublicManifestError, PublicPageOriginClaim,
        PublicSectionRoleClaim, SourcedUnitEvidence,
    },
    public_metadata::PublicUnitEvidence,
    public_receipt::{inspect_public_logical_receipt, read_public_logical_receipt},
    section_directory::{
        verify_public_dwg_sections, PublicPageRow, PublicSectionAccess, PublicSectionCodec,
        PublicSectionRow, VerifiedPublicDwgSections,
    },
    DwgVersion,
};

const SOURCE: u64 = u64::MAX;
const FIELD: u64 = u64::MAX - 1;
const REQUIRE: DwgUnitsPolicy = DwgUnitsPolicy::RequireInsunits;
// Same public synthetic object-record data as E1's independent fixture.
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
    // Independent conventional CRC for the invented clear Handles fixture.
    let mut crc = 0xc0c1u16;
    for bit in out[start..]
        .iter()
        .flat_map(|v| (0..8).map(move |i| (v >> i) & 1))
    {
        crc = (crc >> 1) ^ (((crc ^ u16::from(bit)) & 1) * 0xa001);
    }
    out.extend_from_slice(&crc.to_be_bytes());
}
struct Fixture {
    v: DwgVersion,
    payload: Vec<u8>,
    sections: Vec<PublicSectionRow>,
    pages: Vec<PublicPageRow>,
    roles: Vec<PublicSectionRoleClaim>,
    claims: Vec<PublicPageOriginClaim>,
    units: Vec<SourcedUnitEvidence>,
}
impl Fixture {
    fn new(v: DwgVersion, incomplete: bool, bad_crc: bool) -> Self {
        let (line, layer) = if v == DwgVersion::R2010 {
            (LINE_10, LAYER_10)
        } else {
            (LINE_13_18, LAYER_13_18)
        };
        let mut objects = [b"\xca\x0d\0\0".as_slice(), line, layer].concat();
        assert_eq!(objects.len(), 88);
        let mut handles = vec![];
        page(&mut handles, &[16, 53, 28, 0x40 | 49]);
        if incomplete {
            objects.extend_from_slice(&[0x31, 0x32, 0x33]); // unindexed logical range, not interpreted
            objects.extend_from_slice(UNKNOWN);
            page(&mut handles, &[45, 0x80 | 91, 0]);
        }
        page(&mut handles, &[]);
        if bad_crc {
            handles[6] ^= 1;
        }
        let mut payload = if incomplete { vec![0xee, 0xfd] } else { vec![] };
        let mut pages = vec![];
        let mut push = |id, section, logical: usize, bytes: &[u8]| {
            let off = payload.len();
            payload.extend_from_slice(bytes);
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
        // Source page ordering is intentionally different from logical order.
        push(8, 7, 8, &objects[8..]);
        push(22, 2, 0, &handles);
        push(7, 7, 0, &objects[..8]);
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
            push(99, 99, 0, b"not decoded");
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
            payload.push(0xef);
        }
        let claims = pages
            .iter()
            .rev()
            .filter(|p| p.id != 99)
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
        Self {
            v,
            payload,
            sections,
            pages,
            roles,
            claims,
            units: vec![SourcedUnitEvidence {
                source_id: SOURCE,
                evidence: PublicUnitEvidence {
                    source_field_id: FIELD,
                    insunits: 4,
                },
            }],
        }
    }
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
fn common(v: &Value, version: &str) {
    assert_eq!(v["schema"], "tomo.dwg.public-logical-receipt/1");
    assert_eq!(
        v["scope"],
        "supplied_verified_unprotected_public_logical_manifest"
    );
    assert_eq!(v["source_attestation"], "caller_asserted_not_authenticated");
    assert_eq!(v["source_id"], SOURCE.to_string());
    assert_eq!(v["version"], version);
    assert_eq!(v["whole_file_supported"], false);
    assert_eq!(v["contains_geometry_payload"], false);
    assert_eq!(v["units"]["source_units"], "millimetres");
    assert_eq!(v["units"]["metres_per_unit_numerator"], 1);
    assert_eq!(v["units"]["metres_per_unit_denominator"], 1000);
    assert_eq!(
        v["units"]["evidence"][0]["source_field_id"],
        FIELD.to_string()
    );
    assert_eq!(v["units"]["evidence"][0]["insunits"], 4);
    assert_eq!(v["objects"]["selected_layers"][0]["handle"], "16");
    assert_eq!(v["objects"]["selected_layers"][0]["name"], "墙A");
    assert_eq!(
        v["objects"]["selected_entities"],
        json!([
            {"handle":"44","layer_handle":"16","analytic_curve_count":1}
        ])
    );
    assert_eq!(v["object_origins"][0]["handle"], "16");
    assert_eq!(v["object_origins"][1]["handle"], "44");
    assert_eq!(v["object_origins"][1]["disposition"], "exact_geometry");
    assert_eq!(v["object_origins"][1]["object_range"], json!([4, 53]));
    assert_eq!(
        v["object_origins"][1]["object_pages"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(v["objects_preamble"]["logical_range"], json!([0, 4]));
}
#[test]
fn actual_public_manifest_json_three_versions_and_strict_mode() {
    for (v, signature) in [
        (DwgVersion::R2010, "AC1024"),
        (DwgVersion::R2013, "AC1027"),
        (DwgVersion::R2018, "AC1032"),
    ] {
        let f = Fixture::new(v, false, false);
        let proof = f.proof();
        let strict = read_public_logical_receipt(&proof, f.manifest(), REQUIRE).unwrap();
        let bytes = serde_json::to_vec(&strict).unwrap();
        assert_eq!(
            bytes,
            serde_json::to_vec(
                &read_public_logical_receipt(&proof, f.manifest(), REQUIRE).unwrap()
            )
            .unwrap()
        );
        let s: Value = serde_json::from_slice(&bytes).unwrap();
        let mut d = serde_json::to_value(
            inspect_public_logical_receipt(&proof, f.manifest(), REQUIRE).unwrap(),
        )
        .unwrap();
        common(&s, signature);
        assert_eq!(s["mode"], "strict");
        assert_eq!(d["mode"], "diagnostic");
        assert_eq!(s["complete_supplied_public_manifest"], true);
        assert_eq!(s["omissions"]["excluded_objects"], 0);
        assert_eq!(s["omissions"]["unclaimed_public_stored_ranges"], json!([]));
        assert_eq!(s["objects"]["excluded"], json!([]));
        assert_eq!(s["objects"]["coverage"]["section_bytes"], 88);
        assert_eq!(s["objects"]["coverage"]["framed_record_bytes"], 84);
        d["mode"] = json!("strict");
        assert_eq!(s, d);
    }
}
#[test]
fn actual_public_manifest_json_reports_all_omissions_and_strict_refuses() {
    let f = Fixture::new(DwgVersion::R2018, true, false);
    let proof = f.proof();
    let d = serde_json::to_value(
        inspect_public_logical_receipt(&proof, f.manifest(), REQUIRE).unwrap(),
    )
    .unwrap();
    common(&d, "AC1032");
    assert_eq!(d["complete_supplied_public_manifest"], false);
    assert_eq!(d["omissions"]["excluded_objects"], 1);
    assert_eq!(d["omissions"]["unindexed_objects_ranges"], 1);
    assert_eq!(d["omissions"]["unbound_pages"], json!([99]));
    assert_eq!(d["omissions"]["unprocessed_sections"], json!([99]));
    assert_eq!(
        d["omissions"]["unclaimed_public_stored_ranges"],
        json!([[0, 2], [f.payload.len() - 1, f.payload.len()]])
    );
    assert_eq!(d["objects"]["excluded"][0]["handle"], "45");
    assert_eq!(d["objects"]["excluded"][0]["object_type"], 99);
    assert_eq!(
        d["objects"]["excluded"][0]["logical_objects_range"],
        json!([91, 100])
    );
    assert_eq!(d["objects"]["unindexed_logical_ranges"], json!([[88, 91]]));
    assert_eq!(
        d["unindexed_object_origins"][0]["logical_range"],
        json!([88, 91])
    );
    assert_eq!(d["object_origins"][2]["disposition"], "excluded");
    assert!(matches!(
        read_public_logical_receipt(&proof, f.manifest(), REQUIRE),
        Err(PublicManifestError::Incomplete(_))
    ));
}
#[test]
fn receipt_never_admits_protected_unknown_or_corrupt_evidence() {
    let f = Fixture::new(DwgVersion::R2018, false, true);
    for access in [
        PublicSectionAccess::Protected,
        PublicSectionAccess::Indeterminate,
    ] {
        assert!(
            verify_public_dwg_sections(f.v, access, &f.payload, &f.sections, &f.pages).is_err()
        );
    }
    let proof = f.proof();
    assert!(matches!(
        inspect_public_logical_receipt(&proof, f.manifest(), REQUIRE),
        Err(PublicManifestError::Objects(
            LogicalDirectoryError::MapChecksum { .. }
        ))
    ));
    assert!(matches!(
        read_public_logical_receipt(&proof, f.manifest(), REQUIRE),
        Err(PublicManifestError::Objects(
            LogicalDirectoryError::MapChecksum { .. }
        ))
    ));
}
