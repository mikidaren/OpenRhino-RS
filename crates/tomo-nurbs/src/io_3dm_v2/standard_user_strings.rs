//! Diagnostic-only decoder for the V5–V8 framed standard OpenNURBS UserStringList.
//! General lists remain diagnostic-only. Strict IO admits solely the specifically
//! validated TOMO authored identity metadata, never arbitrary user strings.
use super::*;
use serde::Serialize;

const USER_DATA: u32 = 0x0002_7ffd;
const USER_HEADER: u32 = 0x0002_fff9;
const ANON: u32 = 0x4000_8000;
const END_CLASS: u32 = 0x8002_7fff;
pub(super) const ATTR_DATA: u32 = 0x0200_0073;
const MAX_LISTS: usize = 4096;
const MAX_LIST_BYTES: u64 = 256 * 1024;
const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024;
const LIST_ID: [u8; 16] = [
    0x29, 0xde, 0x28, 0xce, 0xc5, 0xf4, 0xaa, 0x4f, 0xa5, 0x0a, 0xc3, 0xa6, 0x84, 0x9b, 0x63, 0x29,
];
const APP_ID: [u8; 16] = [
    0xda, 0xec, 0xb3, 0x17, 0xba, 0x17, 0x45, 0x4e, 0x9e, 0x67, 0xa2, 0xb8, 0xd9, 0xbe, 0x52, 0x0d,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Native3dmUserStringOwner {
    Layer,
    Geometry,
    ObjectAttributes,
}

/// Only the owner and aggregate count can be serialized. Local UI may read
/// strings explicitly. No Debug representation of the stored text.
#[derive(Serialize)]
pub struct Native3dmUserStringList {
    pub owner: Native3dmUserStringOwner,
    pub owner_id: [u8; 16],
    pub class_id: [u8; 16],
    pub entry_count: usize,
    #[serde(skip_serializing)]
    entries: Vec<(String, String)>,
}
impl Native3dmUserStringList {
    pub fn local_entries(&self) -> &[(String, String)] {
        &self.entries
    }
}

#[derive(Serialize)]
pub struct Native3dmStandardUserStrings {
    pub archive_version: u32,
    pub lists: Vec<Native3dmUserStringList>,
    /// Does not certify other tables, omitted geometry or file writeability.
    pub inspection_only: bool,
    pub opaque_user_table_records: usize,
}

#[derive(Default)]
pub(super) struct Collector {
    pub(super) lists: Vec<Native3dmUserStringList>,
    bytes: u64,
}

impl Collector {
    pub(super) fn record(
        &mut self,
        owner: Native3dmUserStringOwner,
        owner_id: [u8; 16],
        class_id: [u8; 16],
        ud: Chunk<'_>,
        version: u32,
    ) -> R<()> {
        if self.lists.len() >= MAX_LISTS || ud.value > MAX_LIST_BYTES {
            return Err(unsupported("standard user string list budget"));
        }
        self.bytes = self
            .bytes
            .checked_add(ud.value)
            .filter(|n| *n <= MAX_TOTAL_BYTES)
            .ok_or_else(|| unsupported("total standard user string budget"))?;
        let entries = decode(ud, version)?;
        self.lists.push(Native3dmUserStringList {
            owner,
            owner_id,
            class_id,
            entry_count: entries.len(),
            entries,
        });
        Ok(())
    }
}

pub(super) fn class_tail<'a>(r: &mut Read<'a>) -> R<Option<Chunk<'a>>> {
    if r.0.starts_with(&USER_DATA.to_le_bytes()) {
        let ud = r.expect(USER_DATA)?;
        if !r.0.starts_with(&END_CLASS.to_le_bytes()) {
            return Err(unsupported("multiple or unknown native class extensions"));
        }
        r.end(END_CLASS)?;
        Ok(Some(ud))
    } else {
        if !r.0.starts_with(&END_CLASS.to_le_bytes()) {
            return Err(unsupported("unknown native class extension"));
        }
        r.end(END_CLASS)?;
        Ok(None)
    }
}

pub(super) fn attributes_chunk(c: Chunk<'_>) -> R<Chunk<'_>> {
    let mut r = Read(c.data);
    class_tail(&mut r)?.ok_or_else(|| unsupported("empty attributes user data container"))
}

fn decode(ud: Chunk<'_>, version: u32) -> R<Vec<(String, String)>> {
    if ud.tag != USER_DATA || !matches!(version, 50 | 60 | 70 | 80) {
        return Err(unsupported("standard user string archive profile"));
    }
    let mut r = Read(ud.data);
    if r.byte()? != 0x22 {
        return Err(unsupported("standard user string userdata header version"));
    }
    let hdr = r.expect(USER_HEADER)?;
    hdr.check(&[hdr.data])?;
    let mut h = Read(hdr.data);
    if h.bytes::<16>()? != LIST_ID || h.bytes::<16>()? != LIST_ID {
        return Err(unsupported("not standard OpenNURBS user strings"));
    }
    if h.i32()? <= 0 {
        return Err(unsupported("unsupported standard user string copy count"));
    }
    for i in 0..16 {
        if h.f64()? != if i % 5 == 0 { 1.0 } else { 0.0 } {
            return Err(unsupported("non-identity user string metadata transform"));
        }
    }
    if h.bytes::<16>()? != APP_ID || h.byte()? != 0 {
        return Err(unsupported(
            "unknown or nonstandard user string application",
        ));
    }
    if h.u32()? != version || h.u32()? == 0 {
        return Err(unsupported("standard user string producer version"));
    }
    h.done()?;
    let wrapper = r.expect(ANON)?;
    // Nested chunk bytes do not feed parent CRC; wrapper has no own fields.
    wrapper.check(&[])?;
    r.done()?;
    let mut w = Read(wrapper.data);
    let list = w.expect(ANON)?;
    w.done()?;
    let mut l = Read(list.data);
    version_one(&mut l)?;
    let count = l.u32()? as usize;
    list.check(&[&list.data[..12]])?;
    if count > 1024 {
        return Err(unsupported("standard user string record budget"));
    }
    let mut seen = BTreeSet::new();
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let entry = l.expect(ANON)?;
        entry.check(&[entry.data])?;
        let mut e = Read(entry.data);
        version_one(&mut e)?;
        let key = metadata_inventory::utf16(&mut e)?;
        let value = metadata_inventory::utf16(&mut e)?;
        e.done()?;
        // Initial narrow profile mirrors McNeel ordinal ignore-case for
        // ASCII keys. Unicode values are supported without lossy conversion.
        if key.is_empty() || !key.is_ascii() || value.is_empty() {
            return Err(unsupported("unsupported standard user string key/value"));
        }
        if !seen.insert(key.to_ascii_lowercase()) {
            return Err(bad("duplicate standard user string key"));
        }
        entries.push((key, value));
    }
    l.done()?;
    Ok(entries)
}

/// Decode precisely one bounded ObjectAttributes list. No unknown keys, owner
/// classes or user data are silently dropped by the strict native path.
pub(super) fn identity_value(c:Chunk<'_>,version:u32)->R<(String,String)>{
    // Keep the strict modern authored-identity admission boundary independent
    // from the broader diagnostic standard-text reader.
    if !matches!(version,70|80){return Err(unsupported("standard user string archive profile"))}
    if c.tag!=ATTR_DATA || c.value > MAX_LIST_BYTES{return Err(unsupported("unexpected identity list envelope"))}
    let ud=attributes_chunk(c)?;
    let entries=decode(ud,version)?;
    match entries.as_slice(){
        [(k,v)] if (k==authored_identity::KEY||k==authored_identity::ENTITY_KEY) && v.len()<=authored_identity::MAX_JSON => Ok((k.clone(),v.clone())),
        _=>Err(unsupported("unrepresented object attributes user data")),
    }
}

pub(super) fn write_identity(w:&mut write_container::ChunkWriter<'_>,key:&str,value:&str,archive:u32)->R<()> {
    if value.len()>authored_identity::MAX_JSON || !matches!(archive,70|80){return Err(unsupported("native identity budget or version"))}
    fn u32v(w:&mut write_container::ChunkWriter<'_>,v:u32)->R<()>{w.raw(&v.to_le_bytes())}
    fn wide(w:&mut write_container::ChunkWriter<'_>,s:&str)->R<()>{
        u32v(w,u32::try_from(s.encode_utf16().count()+1).map_err(|_|bad("native identity UTF16 length"))?)?;
        for u in s.encode_utf16(){w.raw(&u.to_le_bytes())?;}w.raw(&[0,0])
    }
    w.long(ATTR_DATA,|p|{
        p.long(USER_DATA,|u|{
            u.raw(&[0x22])?;
            u.long(USER_HEADER,|h|{
                h.raw(&LIST_ID)?;h.raw(&LIST_ID)?;u32v(h,1)?;
                for i in 0..16{h.raw(&(if i%5==0 {1f64} else {0f64}).to_le_bytes())?;}
                h.raw(&APP_ID)?;h.raw(&[0])?;u32v(h,archive)?;u32v(h,write_container::NATIVE_COMPAT_VERSION as u32)
            })?;
            u.long(ANON,|wrapper|wrapper.long(ANON,|list|{
                u32v(list,1)?;u32v(list,0)?;u32v(list,1)?;
                list.long(ANON,|entry|{
                    u32v(entry,1)?;u32v(entry,0)?;wide(entry,key)?;wide(entry,value)
                })
            }))
        })?;
        p.short(END_CLASS,0)
    })
}
fn version_one(r: &mut Read<'_>) -> R<()> {
    if r.i32()? != 1 || r.i32()? != 0 {
        return Err(unsupported("standard user string list or entry version"));
    }
    Ok(())
}

/// Read standard strings locally without changing ordinary metadata output
/// or certifying (or removing) unexamined native tables or extensions.
pub fn read_native_3dm_standard_user_strings(bytes: &[u8]) -> R<Native3dmStandardUserStrings> {
    read_standard_strings_and_layers(bytes).map(|(strings, _)| strings)
}

pub(super) fn read_standard_strings_and_layers(
    bytes: &[u8],
) -> R<(Native3dmStandardUserStrings, Vec<Native3dmLayer>)> {
    let mut collector = Collector::default();
    let metadata = metadata_inventory::read_profile(bytes, Some(&mut collector))?;
    Ok((
        Native3dmStandardUserStrings {
            archive_version: metadata.archive_version,
            lists: collector.lists,
            inspection_only: true,
            opaque_user_table_records: metadata
                .omitted_records
                .iter()
                .filter(|x| x.table_type == 0x1000_0017)
                .count(),
        },
        metadata.layers,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic files authored and independently reopened with McNeel
    // rhino3dm 8.17.0 (OpenNURBS), not reconstructed by this reader.
    // Each version pair comes from the same in-memory source document:
    // a line with its explicit [0,1] domain, one point and one named layer.
    #[test]
    fn v5_v6_diagnostic_text_and_reviewed_reference_match_v7_v8() {
        let versions: [(u32, &[u8], &[u8]);4]=[
            (50,include_bytes!("v56_fixtures/reference-v5.3dm"),include_bytes!("v56_fixtures/strings-v5.3dm")),
            (60,include_bytes!("v56_fixtures/reference-v6.3dm"),include_bytes!("v56_fixtures/strings-v6.3dm")),
            (70,include_bytes!("v56_fixtures/reference-v7.3dm"),include_bytes!("v56_fixtures/strings-v7.3dm")),
            (80,include_bytes!("v56_fixtures/reference-v8.3dm"),include_bytes!("v56_fixtures/strings-v8.3dm")),
        ];
        let mut expected_entities=None;
        let mut expected_layer=None;
        let mut expected_owners=None;
        for (version,reference,strings) in versions {
            let metadata=read_native_3dm_metadata(reference).unwrap();
            let coverage=inspect_native_3dm_table_coverage(reference).unwrap();
            assert_eq!(metadata.archive_version,version);assert_eq!(coverage.archive_version,version);
            assert!(coverage.inspection_only);
            let mut session=KernelSessionV2::new("independent-v56-reference").unwrap();
            let (native,_,reference_coverage)=import_native_3dm_reference_at(reference,&mut session,0).unwrap();
            assert_eq!(reference_coverage.archive_version,version);
            assert_eq!(native.objects.len(),2);
            assert_eq!(native.layers.len(),1);
            assert!(!native.omitted_tables.is_empty());
            assert_eq!(native.layers[0].name,"Independent archive layer");
            let layer_id=native.layers[0].id;
            let entities=session.entities().map(|(_,e)|e.clone()).collect::<Vec<_>>();
            assert_eq!(entities.len(),2);
            if let Some(expected)=&expected_entities {assert_eq!(&entities,expected);} else {expected_entities=Some(entities);}
            if let Some(expected)=expected_layer {assert_eq!(layer_id,expected);} else {expected_layer=Some(layer_id);}
            let report=read_native_3dm_standard_user_strings(strings).unwrap();
            assert_eq!(report.archive_version,version);assert!(report.inspection_only);assert_eq!(report.lists.len(),3);
            let mut owners=Vec::new();
            for row in &report.lists{
                let expected=match row.owner{
                    Native3dmUserStringOwner::Layer=>("layer-key","layer-value"),
                    Native3dmUserStringOwner::Geometry=>("geometry-key","geometry-value"),
                    Native3dmUserStringOwner::ObjectAttributes=>("attr-key","attribute-value"),
                };
                assert_eq!(row.local_entries(),&[(expected.0.to_string(),expected.1.to_string())]);
                owners.push((format!("{:?}",row.owner),row.owner_id));
            }
            owners.sort();
            if let Some(expected)=&expected_owners{assert_eq!(&owners,expected);}else{expected_owners=Some(owners);}
            let local=open_native_3dm_local_reference(strings.to_vec()).unwrap();
            assert_eq!(local.archive_version(),version);
            assert_eq!(local.standard_text_owner_counts().count(),3);
            assert_eq!(local.into_original_archive(),strings);
        }
    }
    #[test]
    fn old_reference_profile_rejects_bad_version_and_truncation() {
        for source in [include_bytes!("v56_fixtures/strings-v5.3dm").as_slice(),include_bytes!("v56_fixtures/strings-v6.3dm").as_slice()] {
            let mut bad=source.to_vec();bad[30..32].copy_from_slice(b"40");
            assert!(inspect_native_3dm_table_coverage(&bad).is_err());
            assert!(read_native_3dm_standard_user_strings(&bad).is_err());
            assert!(open_native_3dm_local_reference(bad).is_err());
            let truncated=&source[..source.len()-1];
            assert!(inspect_native_3dm_table_coverage(truncated).is_err());
            assert!(read_native_3dm_standard_user_strings(truncated).is_err());
        }
    }
    fn chunk(tag: u32, body: &[u8], crc_fields: &[u8]) -> Vec<u8> {
        let use_crc = tag & 0x8000 != 0;
        let mut out = tag.to_le_bytes().to_vec();
        out.extend(((body.len() + if use_crc { 4 } else { 0 }) as u64).to_le_bytes());
        out.extend(body);
        if use_crc {
            out.extend(crc32(&[crc_fields]).to_le_bytes());
        }
        out
    }

    fn wide(s: &[u16], buf: &mut Vec<u8>) {
        buf.extend(((s.len() + 1) as u32).to_le_bytes());
        for u in s {
            buf.extend(u.to_le_bytes());
        }
        buf.extend([0, 0]);
    }

    fn payload(keys: &[&str], value: &[u16], minor: u32, app: [u8; 16]) -> Vec<u8> {
        let mut hd = LIST_ID.to_vec();
        hd.extend(LIST_ID);
        hd.extend(2i32.to_le_bytes());
        for i in 0..16 {
            hd.extend((if i % 5 == 0 { 1.0f64 } else { 0.0 }).to_le_bytes());
        }
        hd.extend(app);
        hd.push(0);
        hd.extend(80u32.to_le_bytes());
        hd.extend(2417003088u32.to_le_bytes());
        let mut body = vec![0x22];
        body.extend(chunk(USER_HEADER, &hd, &hd));
        let mut list = 1u32.to_le_bytes().to_vec();
        list.extend(minor.to_le_bytes());
        list.extend((keys.len() as u32).to_le_bytes());
        for key in keys {
            let mut e = vec![1, 0, 0, 0, 0, 0, 0, 0];
            wide(&key.encode_utf16().collect::<Vec<_>>(), &mut e);
            wide(value, &mut e);
            list.extend(chunk(ANON, &e, &e));
        }
        body.extend(chunk(ANON, &chunk(ANON, &list, &list[..12]), &[]));
        chunk(USER_DATA, &body, &[])
    }

    fn read_payload(b: &[u8]) -> R<Vec<(String, String)>> {
        decode(Read(b).expect(USER_DATA)?, 80)
    }

    #[test]
    fn standard_user_string_profile_checks_crc_versions_utf16_and_aliases() {
        let valid = payload(&["Key"], &[0x6d4b, 0xd834, 0xdd1e], 0, APP_ID);
        assert_eq!(
            read_payload(&valid).unwrap(),
            vec![("Key".into(), "测𝄞".into())]
        );
        let mut bad_crc = valid.clone();
        let n = bad_crc.len();
        bad_crc[n - 8] ^= 1; // list CRC excludes nested entry, wrapper CRC follows list CRC
        assert!(read_payload(&bad_crc).is_err());
        assert!(read_payload(&valid[..valid.len() - 1]).is_err());
        assert!(read_payload(&payload(&["Key"], &[0xd834], 0, APP_ID)).is_err());
        assert!(read_payload(&payload(&["Key"], &[0, 1], 0, APP_ID)).is_err());
        assert!(read_payload(&payload(&["Key"], &[65], 1, APP_ID)).is_err());
        assert!(read_payload(&payload(&["Key"], &[65], 0, [1; 16])).is_err());
        assert!(read_payload(&payload(&["Key", "kEY"], &[65], 0, APP_ID)).is_err());
    }

    #[test]
    #[ignore = "requires independently authored public synthetic V7/V8 fixtures"]
    fn independently_authored_v7_v8_standard_strings_remain_read_only() {
        let dir = std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("fixture directory");
        let dir = std::path::PathBuf::from(dir);
        for version in [7, 8] {
            let control = std::fs::read(dir.join(format!("v{version}-control.3dm"))).unwrap();
            let inventory = read_native_3dm_standard_user_strings(&control).unwrap();
            assert!(inventory.lists.is_empty());
            assert!(inventory.opaque_user_table_records > 0);
            for (site, owner) in [
                ("layer", Native3dmUserStringOwner::Layer),
                ("geometry", Native3dmUserStringOwner::Geometry),
                ("attributes", Native3dmUserStringOwner::ObjectAttributes),
            ] {
                let src = std::fs::read(dir.join(format!("v{version}-{site}.3dm"))).unwrap();
                let report = read_native_3dm_standard_user_strings(&src).unwrap();
                assert_eq!(report.archive_version, version * 10);
                assert!(report.inspection_only);
                assert!(report.opaque_user_table_records > 0);
                assert_eq!(report.lists.len(), 1);
                let list = &report.lists[0];
                assert_ne!(list.owner_id, [0; 16]);
                assert_eq!(list.owner, owner);
                assert_eq!(
                    list.local_entries(),
                    &[(format!("tomo.compat.{site}"), "测试 𝄞 café".into())]
                );
                let safe = serde_json::to_string(&report).unwrap();
                assert!(!safe.contains("tomo.compat."));
                assert!(!safe.contains("café"));
                assert!(read_native_3dm(&src).is_err());
            }
        }
    }
}

#[cfg(test)]
mod additional_owner_tests {
    use super::*;

    #[test]
    #[ignore = "requires independent public synthetic V7/V8 owner fixtures"]
    fn independently_authored_v7_v8_additional_user_string_owners() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR").expect("fixture directory"),
        );
        for version in [7, 8] {
            for class in ["PolylineCurve", "NurbsSurface", "TextDot", "Extrusion"] {
                for (site, owner) in [
                    ("clean", None),
                    ("geometry", Some(Native3dmUserStringOwner::Geometry)),
                    (
                        "attributes",
                        Some(Native3dmUserStringOwner::ObjectAttributes),
                    ),
                ] {
                    let source =
                        std::fs::read(dir.join(format!("{class}-v{version}-{site}.3dm"))).unwrap();
                    let result = read_native_3dm_standard_user_strings(&source);
                    // The low-level raw reader may retain an incomplete graph.
                    // Strict CLI publication must still refuse the exact source:
                    // either prepare fails or the graph contains a non-History
                    // omission. No source data is stripped by this test.
                    if let Ok((graph, _)) = prepare_native_3dm_document(&source) {
                        assert!(
                            graph.source_omissions.len() > 1
                                || graph
                                    .source_omissions
                                    .iter()
                                    .any(|o| (o.type_code, o.byte_length) != (0x10000026, 12)),
                            "strict publication would admit {class}-{version}-{site}"
                        );
                    }
                    let result = result.unwrap();
                    assert!(result.inspection_only);
                    assert!(result.opaque_user_table_records > 0);
                    assert_eq!(result.archive_version, version * 10);
                    if let Some(owner) = owner {
                        assert_eq!(result.lists.len(), 1);
                        let list = &result.lists[0];
                        assert_eq!(list.owner, owner);
                        assert_ne!(list.owner_id, [0; 16]);
                        assert_eq!(
                            list.local_entries(),
                            &[(format!("tomo.sample.{site}"), "测试 𝄞 café".into())]
                        );
                        assert!(!serde_json::to_string(&result)
                            .unwrap()
                            .contains("tomo.sample."));
                        // Flip source CLASS_DATA's CRC. Following exact
                        // framing avoids guessing the owner from a UUID scan.
                        let mut top = Read(&source[32..]);
                        let table = loop {
                            let c = top.chunk().unwrap();
                            if c.tag == 0x10000013 {
                                break c;
                            }
                        };
                        let row = Read(table.data).expect(0x20008070).unwrap();
                        let mut rr = Read(row.data);
                        rr.expect(0x82000071).unwrap();
                        let cl = rr.expect(CLASS).unwrap();
                        let mut c = Read(cl.data);
                        c.expect(0x2fffb).unwrap();
                        let data = c.expect(CLASS_DATA).unwrap();
                        let offset = data.data.as_ptr() as usize - source.as_ptr() as usize;
                        let mut damaged = source.clone();
                        damaged[offset + data.data.len()] ^= 1;
                        assert!(read_native_3dm_standard_user_strings(&damaged).is_err());
                        if class == "Extrusion" {
                            assert_nested_extrusion_refuses(&source, data);
                        }
                    } else {
                        assert!(result.lists.is_empty());
                    }
                }
            }
        }
    }

    fn assert_nested_extrusion_refuses(source: &[u8], data: Chunk<'_>) {
        const ANON: u32 = 0x40008000;
        let off = |c: &Chunk<'_>| c.data.as_ptr() as usize - source.as_ptr() as usize;
        let extrusion = Read(data.data).expect(ANON).unwrap();
        let mut er = Read(&extrusion.data[8..]);
        let class = er.expect(CLASS).unwrap();
        er.take(161).unwrap(); // Direct 1.3 fields after the profile child.
        let cache = er.expect(ANON).unwrap();
        er.done().unwrap();
        let mut c = Read(class.data);
        let cid = c.expect(0x2fffb).unwrap();
        let curve = c.expect(CLASS_DATA).unwrap();
        for chunk in [&extrusion, &cid, &curve, &cache] {
            let end = chunk.data.as_ptr() as usize - source.as_ptr() as usize + chunk.data.len();
            let mut changed = source.to_vec();
            changed[end] ^= 1;
            assert!(read_native_3dm_standard_user_strings(&changed).is_err());
        }
        // A correct child CRC is not enough: a nonempty mesh cache
        // marker must fail closed without permitting unparsed meshes.
        let start = off(&cache);
        let mut changed = source.to_vec();
        changed[start + 8] = 1;
        let crc = crc32(&[&changed[start..start + 9]]);
        changed[start + 9..start + 13].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            read_native_3dm_standard_user_strings(&changed), Err(ref e)
                if e.to_string().contains("nonempty Extrusion owner mesh cache")
        ));
        // Likewise a correctly checksummed but unknown nested profile UUID.
        let start = off(&cid);
        let mut changed = source.to_vec();
        changed[start] ^= 1;
        let crc = crc32(&[&changed[start..start + 16]]);
        changed[start + 16..start + 20].copy_from_slice(&crc.to_le_bytes());
        assert!(matches!(
            read_native_3dm_standard_user_strings(&changed), Err(ref e)
                if e.to_string().contains("unverified Extrusion profile class")
        ));
    }
}
