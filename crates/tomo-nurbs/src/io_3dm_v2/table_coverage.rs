//! Independent read-only coverage ledger. No admission or rewrite use.
use super::*;
use serde::Serialize;

const PROPERTIES: u32 = 0x1000_0014;
const SETTINGS: u32 = 0x1000_0015;
const USER: u32 = 0x1000_0017;
const HISTORY: u32 = 0x1000_0026;
const UNITS: u32 = 0x2000_8031;
const USER_ID: u32 = 0x2000_8080;
const USER_BODY: u32 = 0x2000_0081;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Native3dmRecordCoverage {
    ProducerVersionFraming,
    /// Native model/checkpoint stores the units enum and derived scale. This
    /// diagnostic validates the full Units record, not persistence of every field.
    UnitsDecodedDocumentUsesUnitSystemOnly,
    OpaqueUserTableIdentityWrapper,
    OpaqueUserTablePayload,
    Unrepresented,
}

#[derive(Debug, Serialize)]
pub struct Native3dmCoverageRecord {
    pub type_code: u32,
    pub byte_length: u64,
    pub short_value: Option<u64>,
    pub coverage: Native3dmRecordCoverage,
}

#[derive(Debug, Serialize)]
pub struct Native3dmCoverageTable {
    pub type_code: u32,
    pub byte_length: u64,
    /// Proven by exact traversal to the zero end marker with no records.
    pub empty: bool,
    pub records: Vec<Native3dmCoverageRecord>,
}

#[derive(Debug, Serialize)]
pub struct Native3dmTableCoverage {
    pub archive_version: u32,
    pub inspection_only: bool,
    pub focus_tables: Vec<Native3dmCoverageTable>,
    /// Other table headers were framed only. Blocks, geometry, attributes,
    /// and any class user strings are not covered by this table ledger.
    pub unexamined_table_types: Vec<u32>,
    pub unit_details: Option<Native3dmUnitSettings>,
}

/// Only Properties, Settings, User/plug-in and History table coverage.
/// Unrepresented entries remain unrepresented, even with a zero inline value
/// or zero payload bytes. No raw private records or property text is emitted.
pub fn inspect_native_3dm_table_coverage(bytes: &[u8]) -> R<Native3dmTableCoverage> {
    inspect_coverage(bytes, false)
}

/// Reviewed geometry-reference scope: only the standard RDK document plugin
/// identity is eligible for retention as opaque original bytes. Its payload
/// is NOT interpreted, merged into the native document, or asserted empty.
/// The caller must preserve the complete source archive alongside the result.
pub fn inspect_native_3dm_reference_metadata(bytes: &[u8]) -> R<Native3dmTableCoverage> {
    inspect_coverage(bytes, true)
}

fn inspect_coverage(bytes: &[u8], reference: bool) -> R<Native3dmTableCoverage> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(unsupported("native table coverage byte budget"));
    }
    let mut r = Read(bytes);
    let h = r.take(32)?;
    if !h.starts_with(b"3D Geometry File Format ") {
        return Err(bad("invalid native archive header"));
    }
    let version = match std::str::from_utf8(&h[24..])
        .map_err(|_| bad("invalid native archive version"))?
        .trim_start_matches(' ')
    {
        "50" => 50,
        "60" => 60,
        "70" => 70,
        "80" => 80,
        _ => return Err(unsupported("native table coverage archive version")),
    };
    r.expect(1)?;
    let mut out = Native3dmTableCoverage {
        archive_version: version,
        inspection_only: true,
        focus_tables: Vec::new(),
        unexamined_table_types: Vec::new(),
        unit_details: None,
    };
    let mut seen = BTreeSet::new();
    let mut budget = 200_000usize;
    loop {
        let t = r.chunk()?;
        if t.tag == 0x7fff {
            let mut end = Read(t.data);
            if u64::from_le_bytes(end.bytes()?) != bytes.len() as u64 {
                return Err(bad("native EOF size mismatch"));
            }
            end.done()?;
            r.done()?;
            return Ok(out);
        }
        if t.tag & 0xffff_0000 != 0x1000_0000 {
            return Err(bad("unexpected native table type"));
        }
        take_budget(&mut budget)?;
        if !matches!(t.tag, PROPERTIES | SETTINGS | USER | HISTORY) {
            out.unexamined_table_types.push(t.tag);
            continue;
        }
        if t.tag != USER && !seen.insert(t.tag) {
            return Err(bad("duplicate native coverage table"));
        }
        let mut body = Read(t.data);
        let mut records = Vec::new();
        if t.tag == USER {
            // A plugin table is identified by the verified structural order,
            // not by guessing a plugin from a filename or interpreting bytes.
            // No assertion that unknown CRC/payload semantics were examined.
            let identity = body.expect(USER_ID)?;
            if identity.data.len() < 16 || identity.data[..16] == [0; 16] {
                return Err(bad("invalid native user table identity wrapper"));
            }
            // OpenNURBS RDK document data plugin UUID, in archive byte order:
            // 16592d58-4a2f-401d-bf5e-3b87741c1b1b. Unknown plugins are not
            // silently admitted by the reference profile.
            const RDK: [u8; 16] = [
                0x58, 0x2d, 0x59, 0x16, 0x2f, 0x4a, 0x1d, 0x40, 0xbf, 0x5e, 0x3b, 0x87, 0x74, 0x1c,
                0x1b, 0x1b,
            ];
            if reference {
                if identity.crc != Some(crc32(&[&identity.data[..16]])) {
                    return Err(bad("invalid native plugin identity CRC"));
                }
                if identity.data[..16] != RDK {
                    return Err(unsupported(
                        "unknown user/plugin table in geometry reference",
                    ));
                }
                if !seen.insert(USER) {
                    return Err(bad("duplicate RDK document table"));
                }
            }
            let payload = body.expect(USER_BODY)?;
            body.end(TABLE_END)?;
            take_budget(&mut budget)?;
            take_budget(&mut budget)?;
            records.push(record(
                identity,
                Native3dmRecordCoverage::OpaqueUserTableIdentityWrapper,
            ));
            records.push(record(
                payload,
                Native3dmRecordCoverage::OpaqueUserTablePayload,
            ));
        } else {
            let mut saw_producer = false;
            loop {
                let row = body.chunk()?;
                if row.tag == TABLE_END {
                    if row.value != 0 {
                        return Err(bad("invalid native table coverage terminator"));
                    }
                    body.done()?;
                    break;
                }
                take_budget(&mut budget)?;
                let state = match (t.tag, row.tag) {
                    (PROPERTIES, write_container::OPENNURBS_VERSION) => {
                        if saw_producer || row.value == 0 || row.value > u32::MAX.into() {
                            return Err(bad("invalid or repeated native producer version"));
                        }
                        saw_producer = true;
                        Native3dmRecordCoverage::ProducerVersionFraming
                    }
                    (SETTINGS, UNITS) => {
                        let units = metadata_inventory::decode_unit_settings(Chunk {
                            tag: row.tag,
                            value: row.value,
                            data: row.data,
                            crc: row.crc,
                        })?;
                        if out.unit_details.replace(units).is_some() {
                            return Err(bad("repeated native units"));
                        }
                        Native3dmRecordCoverage::UnitsDecodedDocumentUsesUnitSystemOnly
                    }
                    _ => Native3dmRecordCoverage::Unrepresented,
                };
                records.push(record(row, state));
            }
        }
        out.focus_tables.push(Native3dmCoverageTable {
            type_code: t.tag,
            byte_length: t.value,
            empty: records.is_empty(),
            records,
        });
    }
}

fn take_budget(budget: &mut usize) -> R<()> {
    *budget = budget
        .checked_sub(1)
        .ok_or_else(|| unsupported("native table coverage record budget"))?;
    Ok(())
}

fn record(c: Chunk<'_>, coverage: Native3dmRecordCoverage) -> Native3dmCoverageRecord {
    let short_value = (c.tag & 0x8000_0000 != 0).then_some(c.value);
    Native3dmCoverageRecord {
        type_code: c.tag,
        byte_length: if short_value.is_some() { 0 } else { c.value },
        short_value,
        coverage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(tag: u32, body: &[u8], short: u64) -> Vec<u8> {
        let mut out = tag.to_le_bytes().to_vec();
        let body_crc = tag & 0x8000_0000 == 0 && tag & 0x8000 != 0;
        let n = if tag & 0x8000_0000 != 0 {
            assert!(body.is_empty());
            short
        } else {
            (body.len() + if body_crc { 4 } else { 0 }) as u64
        };
        out.extend(n.to_le_bytes());
        out.extend(body);
        if body_crc {
            out.extend(crc32(&[body]).to_le_bytes());
        }
        out
    }

    fn table(tag: u32, mut rows: Vec<Vec<u8>>) -> Vec<u8> {
        rows.push(chunk(TABLE_END, &[], 0));
        chunk(tag, &rows.concat(), 0)
    }

    fn archive(tables: Vec<Vec<u8>>) -> Vec<u8> {
        let mut b = b"3D Geometry File Format       80".to_vec();
        assert_eq!(b.len(), 32);
        b.extend(chunk(1, &[], 0));
        b.extend(tables.concat());
        let total = (b.len() + 20) as u64;
        b.extend(chunk(0x7fff, &total.to_le_bytes(), 0));
        b
    }

    fn units() -> Vec<u8> {
        let mut b = 102u32.to_le_bytes().to_vec();
        b.extend(4u32.to_le_bytes()); // metre
        for x in [0.001f64, 0.01, 0.01] {
            b.extend(x.to_le_bytes());
        }
        b.extend(0u32.to_le_bytes());
        b.extend(3u32.to_le_bytes());
        b.extend(1.0f64.to_le_bytes());
        b.extend(0u32.to_le_bytes()); // empty standard unit name
        chunk(UNITS, &b, 0)
    }

    #[test]
    fn native_coverage_does_not_confuse_values_or_empty_payloads_with_empty_tables() {
        let input = archive(vec![
            table(
                PROPERTIES,
                vec![
                    chunk(write_container::OPENNURBS_VERSION, &[], 2417003088),
                    chunk(0x20008021, &[], 0),
                ],
            ),
            table(SETTINGS, vec![units(), chunk(0xa0000038, &[], 0)]),
            table(HISTORY, vec![]),
            table(
                USER,
                vec![chunk(USER_ID, &[9; 16], 0), chunk(USER_BODY, &[], 0)],
            ),
        ]);
        let out = inspect_native_3dm_table_coverage(&input).unwrap();
        assert_eq!(out.focus_tables.len(), 4);
        let p = &out.focus_tables[0];
        assert!(!p.empty);
        assert_eq!(
            p.records[0].coverage,
            Native3dmRecordCoverage::ProducerVersionFraming
        );
        assert_eq!(p.records[0].byte_length, 0);
        assert_eq!(p.records[0].short_value, Some(2417003088));
        assert_eq!(
            p.records[1].coverage,
            Native3dmRecordCoverage::Unrepresented
        );
        let s = &out.focus_tables[1];
        assert_eq!(
            s.records[0].coverage,
            Native3dmRecordCoverage::UnitsDecodedDocumentUsesUnitSystemOnly
        );
        assert_eq!(out.unit_details.unwrap().metres_per_unit, 1.0);
        assert_eq!(s.records[1].short_value, Some(0));
        assert_eq!(
            s.records[1].coverage,
            Native3dmRecordCoverage::Unrepresented
        );
        assert!(out.focus_tables[2].empty);
        assert!(!out.focus_tables[3].empty);
        assert_eq!(out.focus_tables[3].records[1].byte_length, 0);
        assert_eq!(
            out.focus_tables[3].records[1].coverage,
            Native3dmRecordCoverage::OpaqueUserTablePayload
        );

        for invalid in [
            archive(vec![table(USER, vec![])]),
            archive(vec![table(USER, vec![chunk(USER_ID, &[9; 16], 0)])]),
            archive(vec![table(SETTINGS, vec![units(), units()])]),
            archive(vec![table(
                PROPERTIES,
                vec![chunk(write_container::OPENNURBS_VERSION, &[], 0)],
            )]),
            archive(vec![chunk(HISTORY, &chunk(TABLE_END, &[], 1), 0)]),
        ] {
            assert!(inspect_native_3dm_table_coverage(&invalid).is_err());
        }
        let mut crc_bad = units();
        let last = crc_bad.len() - 1;
        crc_bad[last] ^= 1;
        assert!(
            inspect_native_3dm_table_coverage(&archive(vec![table(SETTINGS, vec![crc_bad])]))
                .is_err()
        );
    }

    #[test]
    #[ignore = "requires the independent synthetic McNeel V7/V8 controls"]
    fn independently_authored_native_table_coverage() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("fixture directory"),
        );
        for version in [7, 8] {
            let raw = std::fs::read(dir.join(format!("v{version}-control.3dm"))).unwrap();
            let d = inspect_native_3dm_table_coverage(&raw).unwrap();
            assert!(d.inspection_only);
            assert_eq!(d.archive_version, version * 10);
            let table = |kind| d.focus_tables.iter().find(|t| t.type_code == kind).unwrap();
            assert_eq!(
                table(PROPERTIES).records[0].coverage,
                Native3dmRecordCoverage::ProducerVersionFraming
            );
            assert!(table(PROPERTIES)
                .records
                .iter()
                .any(|r| r.coverage == Native3dmRecordCoverage::Unrepresented));
            assert_eq!(
                table(SETTINGS)
                    .records
                    .iter()
                    .filter(|r| r.coverage
                        == Native3dmRecordCoverage::UnitsDecodedDocumentUsesUnitSystemOnly)
                    .count(),
                1
            );
            assert!(table(SETTINGS)
                .records
                .iter()
                .any(|r| r.coverage == Native3dmRecordCoverage::Unrepresented));
            assert!(table(HISTORY).empty);
            assert!(!table(USER).empty);
            assert_eq!(
                table(USER).records[1].coverage,
                Native3dmRecordCoverage::OpaqueUserTablePayload
            );
        }
    }
}
