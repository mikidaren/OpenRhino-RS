//! Archive-local standalone selection proof; no project/host edit permission.
use super::*;

const BLOCK_TABLE: u32 = 0x1000_0021;
const LAYER_TABLE: u32 = 0x1000_0011;
const OBJECT_TABLE: u32 = 0x1000_0013;

pub struct ArchiveLocalIndependentSelectionRequest {
    pub object_id: [u8; 16],
    pub expected_layer_id: [u8; 16],
    pub expected_unit: Native3dmReferenceLengthUnit,
    pub expected_source_sha256: [u8; 32],
}

/// Proven source-local independence in the narrow native metadata profile.
/// Not a visible viewport, a complete semantic import, world placement,
/// project edit permission or a transferable token. No Serde, Clone or public
/// construction. Geometry copies do not carry group/material assignments.
pub struct Native3dmIndependentSelection<'a> {
    source: &'a Native3dmLocalReference,
    object_id: [u8; 16],
    layer_index: i32,
    layer_chain_leaf_to_root: Vec<[u8; 16]>,
    unit: Native3dmReferenceLengthUnit,
    sha: [u8; 32],
    unrepresented_settings: usize,
}

impl<'a> Native3dmIndependentSelection<'a> {
    pub fn object_id(&self) -> [u8; 16] {
        self.object_id
    }
    pub fn layer_index(&self) -> i32 {
        self.layer_index
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.sha
    }
    pub fn layer_chain_leaf_to_root(&self) -> &[[u8; 16]] {
        &self.layer_chain_leaf_to_root
    }
    pub fn unrepresented_settings(&self) -> usize {
        self.unrepresented_settings
    }
    pub fn table_coverage(&self) -> &Native3dmTableCoverage {
        self.source.table_coverage()
    }

    // These can reuse the digest because the private proof and the preparation
    // borrow the same immutable source handle. No wider caller-supplied set
    // of object/layer/coordinate values can enter from this proof.
    pub fn prepare_line(&self) -> R<PreparedNative3dmReferenceLine<'a>> {
        self.source.prepare_archive_local_reference_line(
            &ArchiveLocalReferenceLineRequest {
                object_id: self.object_id,
                expected_unit: self.unit,
                expected_source_sha256: self.sha,
            },
            |_| Ok(self.sha),
        )
    }
    pub fn prepare_polyline(&self) -> R<PreparedNative3dmReferencePolyline<'a>> {
        self.source.prepare_archive_local_reference_polyline(
            &ArchiveLocalReferencePolylineRequest {
                object_id: self.object_id,
                expected_unit: self.unit,
                expected_source_sha256: self.sha,
            },
            |_| Ok(self.sha),
        )
    }
    pub fn prepare_surface(&self) -> R<PreparedNative3dmReferenceSurface<'a>> {
        self.source.prepare_archive_local_reference_surface(
            &ArchiveLocalReferenceSurfaceRequest {
                object_id: self.object_id,
                expected_unit: self.unit,
                expected_source_sha256: self.sha,
            },
            |_| Ok(self.sha),
        )
    }
}

impl Native3dmLocalReference {
    /// Require Normal mode, no Parent material or selected groups, effective
    /// base layer visibility/unlocked state, and an exact empty block table.
    /// This does not establish that unrepresented global/viewport context has
    /// no effects. Caller must keep a copy archive-local and separate.
    pub fn verify_archive_local_selection_independence(
        &self,
        request: &ArchiveLocalIndependentSelectionRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<Native3dmIndependentSelection<'_>> {
        let bound = self.bind_reference_source(
            request.object_id,
            request.expected_unit,
            request.expected_source_sha256,
            sha256,
        )?;
        if bound.layer_id != request.expected_layer_id || request.expected_layer_id == [0; 16] {
            return Err(bad(
                "archive-local independent selection layer UUID mismatch",
            ));
        }
        let (blocks, layers, objects) = selection_tables(&self.original)?;
        let mut blocks_body = Read(blocks.data);
        if blocks_body.chunk()?.tag != TABLE_END {
            return Err(unsupported(
                "archive-local independence requires an empty block definition table",
            ));
        }
        Read(blocks.data).end(TABLE_END)?;
        let attrs = selected_attributes(objects, bound.raw.object_id, bound.raw.layer_index)?;
        if attrs.mode != 0 {
            return Err(unsupported(
                "archive-local independent selection object must be Normal",
            ));
        }
        if attrs.material_source == Native3dmMaterialSource::Parent {
            return Err(unsupported(
                "archive-local independent selection has Parent material",
            ));
        }
        if !attrs.group_indices.is_empty() {
            return Err(unsupported(
                "archive-local independent selection group membership would be omitted",
            ));
        }
        let chain = selected_layer_chain(layers, bound.layer_id)?;
        Ok(Native3dmIndependentSelection {
            source: self,
            object_id: bound.raw.object_id,
            layer_index: bound.raw.layer_index,
            layer_chain_leaf_to_root: chain,
            unit: bound.unit,
            sha: bound.sha,
            unrepresented_settings: bound.raw.source_settings_unrepresented,
        })
    }
}

fn selection_tables(bytes: &[u8]) -> R<(Chunk<'_>, Chunk<'_>, Chunk<'_>)> {
    let mut r = Read(bytes);
    r.take(32)?;
    r.expect(1)?;
    let mut selected = [None, None, None];
    loop {
        let c = r.chunk()?;
        if c.tag == 0x7fff {
            break;
        }
        let target = match c.tag {
            BLOCK_TABLE => &mut selected[0],
            LAYER_TABLE => &mut selected[1],
            OBJECT_TABLE => &mut selected[2],
            _ => continue,
        };
        if target.replace(c).is_some() {
            return Err(bad("duplicate archive-local independence table"));
        }
    }
    let [Some(blocks), Some(layers), Some(objects)] = selected else {
        return Err(unsupported("missing archive-local independence table"));
    };
    Ok((blocks, layers, objects))
}

fn selected_attributes(table: Chunk<'_>, object: [u8; 16], layer: i32) -> R<Native3dmAttributes> {
    let mut r = Read(table.data);
    loop {
        let row = r.chunk()?;
        if row.tag == TABLE_END {
            return Err(bad("missing selected object in archive-local proof"));
        }
        if row.tag != 0x2000_8070 {
            return Err(bad("archive-local proof object row"));
        }
        row.check(&[])?;
        let mut rr = Read(row.data);
        rr.expect(0x8200_0071)?;
        rr.expect(CLASS)?;
        let a = rr.expect(0x0200_8072)?;
        a.check(&[a.data])?;
        let mut ar = Read(a.data);
        let v = ar.byte()?;
        if ar.bytes::<16>()? != object {
            continue;
        }
        if v != 0x2d || ar.i32()? != layer {
            return Err(unsupported(
                "archive-local independence attributes version or layer",
            ));
        }
        let attrs = document_metadata::attributes(&mut ar)?;
        ar.done()?;
        return Ok(attrs);
    }
}

fn selected_layer_chain(table: Chunk<'_>, leaf: [u8; 16]) -> R<Vec<[u8; 16]>> {
    let mut r = Read(table.data);
    let mut by_id = BTreeMap::new();
    loop {
        let row = r.chunk()?;
        if row.tag == TABLE_END {
            if row.value != 0 {
                return Err(bad("invalid independence layer terminator"));
            }
            r.done()?;
            break;
        }
        if row.tag != 0x2000_8050 {
            return Err(bad("archive-local proof layer row"));
        }
        row.check(&[])?;
        let mut outer = Read(row.data);
        let class = outer.expect(CLASS)?;
        outer.done()?;
        let mut cr = Read(class.data);
        let id = cr.expect(0x2fffb)?;
        id.check(&[id.data])?;
        let id = id
            .data
            .try_into()
            .map_err(|_| bad("archive-local proof layer class UUID"))?;
        let d = cr.expect(CLASS_DATA)?;
        standard_user_strings::class_tail(&mut cr)?;
        if by_id.len() >= 16_384 {
            return Err(unsupported("independence layer budget"));
        }
        let bytes = d.data;
        let info = decode_layer_class(id, d)?;
        if by_id.insert(info.id, (info, bytes)).is_some() {
            return Err(bad("duplicate archive-local proof layer UUID"));
        }
    }
    let mut chain = Vec::new();
    let mut visited = BTreeSet::new();
    let mut current = leaf;
    while current != [0; 16] {
        if chain.len() >= 128 || !visited.insert(current) {
            return Err(unsupported(
                "invalid or oversized archive-local parent-layer chain",
            ));
        }
        let (layer, payload) = by_id
            .get(&current)
            .ok_or_else(|| bad("missing archive-local parent layer"))?;
        if !layer.visible || layer.locked {
            return Err(unsupported(
                "archive-local independent selection has hidden or locked layer",
            ));
        }
        verify_neutral_layer_extensions(payload)?;
        chain.push(current);
        current = layer.parent_id;
    }
    Ok(chain)
}

// The baseline layer decoder verifies all direct and nested CRCs, and
// validates name/boolean/UUID/parent fields. For independence require the
// exact supported v1.15 optional-field shape from native writer + fixtures:
// empty rendering v1.0 and nil display material UUID plus end byte, nothing
// more. Do not treat a bare trailing zero as proof of optional semantics.
fn verify_neutral_layer_extensions(payload: &[u8]) -> R<()> {
    let mut p = Read(payload);
    if p.byte()? != 0x1f || p.i32()? != 0 {
        return Err(unsupported(
            "archive-local independence layer version or mode",
        ));
    }
    p.take(40)?; // Legacy prefix through obsolete line-style values.
    let name = p.u32()? as usize;
    if !(1..=65_536).contains(&name) {
        return Err(bad("independence layer name length"));
    }
    p.take(2 * name)?;
    p.take(1 + 4 + 4 + 8 + 1 + 16 + 16 + 1)?;
    let display = p.expect(0x4000_8000)?;
    display.check(&[display.data])?;
    let mut rr = Read(display.data);
    if (rr.i32()?, rr.i32()?, rr.i32()?) != (1, 0, 0) {
        return Err(unsupported(
            "nonneutral archive-local layer rendering metadata",
        ));
    }
    rr.done()?;
    if p.bytes::<16>()? != [0; 16] || p.byte()? != 0 {
        return Err(unsupported(
            "unverified archive-local optional layer metadata",
        ));
    }
    p.done()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha_fixture(data: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut command = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        command.stdin.take().unwrap().write_all(data).unwrap();
        let result = command.wait_with_output().unwrap();
        assert!(result.status.success());
        let s = std::str::from_utf8(&result.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        Ok(std::array::from_fn(|i| {
            u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()
        }))
    }

    fn chunk(tag: u32, payload: &[u8], direct_crc: &[u8]) -> Vec<u8> {
        let has_crc = tag & 0x8000 != 0;
        let mut bytes = tag.to_le_bytes().to_vec();
        bytes.extend(((payload.len() + if has_crc { 4 } else { 0 }) as u64).to_le_bytes());
        bytes.extend(payload);
        if has_crc {
            bytes.extend(crc32(&[direct_crc]).to_le_bytes());
        }
        bytes
    }

    fn offset(source: &[u8], at: &[u8]) -> usize {
        at.as_ptr() as usize - source.as_ptr() as usize
    }

    fn rewrite_table(source: &[u8], old: Chunk<'_>, bytes: &[u8]) -> Vec<u8> {
        let i = offset(source, old.data);
        let mut out = source[..i - 12].to_vec();
        out.extend(chunk(old.tag, bytes, &[]));
        out.extend(&source[i + old.data.len()..]);
        // Native EOF payload is its archive byte length, and has no CRC.
        let end = out.len();
        assert_eq!(&out[end - 20..end - 16], &0x7fffu32.to_le_bytes());
        out[end - 8..].copy_from_slice(&(end as u64).to_le_bytes());
        out
    }

    fn with_appended_attrs(source: &[u8], additions: &[u8]) -> Vec<u8> {
        let (_, _, table) = selection_tables(source).unwrap();
        let mut records = Read(table.data);
        let row = records.expect(0x20008070).unwrap();
        let mut rr = Read(row.data);
        rr.expect(0x82000071).unwrap();
        rr.expect(CLASS).unwrap();
        let old = rr.expect(0x02008072).unwrap();
        assert_eq!(old.data.last(), Some(&0));
        // The source fixture has only the name plus the terminator.
        let mut before = Read(&old.data[21..]);
        assert_eq!(before.byte().unwrap(), 1);
        metadata_inventory::utf16(&mut before).unwrap();
        assert_eq!(before.0, &[0]);
        let mut modified = old.data[..old.data.len() - 1].to_vec();
        modified.extend(additions);
        modified.push(0);
        let start = offset(row.data, old.data);
        let mut row_content = row.data[..start - 12].to_vec();
        row_content.extend(chunk(old.tag, &modified, &modified));
        row_content.extend(rr.0);
        let mut body = chunk(row.tag, &row_content, &[]);
        body.extend(records.0);
        rewrite_table(source, table, &body)
    }

    fn with_layer_mutation(source: &[u8], optional: bool) -> Vec<u8> {
        let (_, table, _) = selection_tables(source).unwrap();
        let layer_row = Read(table.data).expect(0x20008050).unwrap();
        let class = Read(layer_row.data).expect(CLASS).unwrap();
        let mut cr = Read(class.data);
        cr.expect(0x2fffb).unwrap();
        let data = cr.expect(CLASS_DATA).unwrap();
        let mut p = Read(data.data);
        p.take(45).unwrap();
        let n = p.u32().unwrap() as usize;
        p.take(2 * n).unwrap();
        let visibility = data.data.len() - p.0.len();
        p.take(51).unwrap();
        let render_start = data.data.len() - p.0.len();
        p.expect(0x40008000).unwrap();
        let suffix_start = data.data.len() - p.0.len();
        let mut result = source.to_vec();
        let off = offset(source, data.data);
        if optional {
            result[off + suffix_start] = 1;
        } else {
            result[off + visibility] = 0;
        }
        let crc = crc32(&[
            &result[off..off + render_start],
            &result[off + suffix_start..off + data.data.len()],
        ]);
        let crc_off = off + data.data.len();
        result[crc_off..crc_off + 4].copy_from_slice(&crc.to_le_bytes());
        result
    }

    #[test]
    fn independence_requires_exact_empty_table_termination() {
        // No tuple of bytes of the same length is an empty table certificate.
        assert!(Read(&[0xff, 0xff, 0xff, 0xff, 1, 0, 0, 0, 0, 0, 0, 0])
            .end(TABLE_END)
            .is_err());
        assert!(Read(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .end(TABLE_END)
            .is_err());
    }

    #[test]
    #[ignore = "requires independently authored public V7/V8 fixtures and sha256sum"]
    fn independently_authored_v7_v8_archive_local_selection_independence() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR").expect("fixture directory"),
        );
        for v in [7, 8] {
            let source =
                std::fs::read(dir.join(format!("PolylineCurve-v{v}-geometry.3dm"))).unwrap();
            let file = open_native_3dm_local_reference(source.clone()).unwrap();
            let (owner, _) = file.standard_text_owner_counts().next().unwrap();
            let raw = file.peek_archive_local_geometry(owner.id).unwrap();
            let layer = file.layer_ids[&raw.layer_index];
            let request = |expected_source_sha256, expected_layer_id| {
                ArchiveLocalIndependentSelectionRequest {
                    object_id: owner.id,
                    expected_layer_id,
                    expected_source_sha256,
                    expected_unit: Native3dmReferenceLengthUnit::Metres,
                }
            };
            let pinned = sha_fixture(&source).unwrap();
            let verified = file
                .verify_archive_local_selection_independence(&request(pinned, layer), sha_fixture)
                .unwrap();
            assert_eq!(verified.object_id(), owner.id);
            assert_eq!(verified.layer_chain_leaf_to_root(), &[layer]);
            assert_eq!(verified.unrepresented_settings(), 15);
            assert_eq!(verified.prepare_polyline().unwrap().object_id(), owner.id);
            assert!(verified.prepare_surface().is_err());
            let mut wrong_layer = layer;
            wrong_layer[0] ^= 1;
            assert!(matches!(file.verify_archive_local_selection_independence(
                &request(pinned,wrong_layer),sha_fixture,
            ), Err(ref e) if e.to_string().contains("layer UUID mismatch")));
            let mut wrong_sha = pinned;
            wrong_sha[0] ^= 1;
            assert!(matches!(file.verify_archive_local_selection_independence(
                &request(wrong_sha,layer),sha_fixture,
            ), Err(ref e) if e.to_string().contains("SHA-256 mismatch")));

            let donor: &[u8] = if v == 7 {
                include_bytes!("j2_fixtures/rhino-m-v7-dirty.3dm")
            } else {
                include_bytes!("j2_fixtures/rhino-m-v8-dirty.3dm")
            };
            let (actual_defs, _, _) = selection_tables(donor).unwrap();
            assert_eq!(Read(actual_defs.data).chunk().unwrap().tag, 0x20008076);
            let (empty_defs, _, _) = selection_tables(&source).unwrap();
            for (mutated, reason) in [
                (
                    with_appended_attrs(&source, &[12, 1]),
                    "object must be Normal",
                ),
                (
                    with_appended_attrs(&source, &[12, 2]),
                    "object must be Normal",
                ),
                (
                    with_appended_attrs(&source, &[12, 3]),
                    "object must be Normal",
                ),
                (with_appended_attrs(&source, &[16, 3]), "Parent material"),
                (
                    with_appended_attrs(&source, &[18, 1, 0, 0, 0, 0, 0, 0, 0]),
                    "group membership",
                ),
                (
                    rewrite_table(&source, empty_defs, actual_defs.data),
                    "empty block definition table",
                ),
                (
                    with_layer_mutation(&source, false),
                    "hidden or locked layer",
                ),
                (
                    with_layer_mutation(&source, true),
                    "optional layer metadata",
                ),
            ] {
                let pinned_mutation = sha_fixture(&mutated).unwrap();
                let altered = open_native_3dm_local_reference(mutated).unwrap();
                // The gate, not malformed bytes or a stale expected digest,
                // must be the cause of refusal.
                assert!(
                    matches!(altered.verify_archive_local_selection_independence(
                    &request(pinned_mutation,layer),sha_fixture
                ), Err(ref e) if e.to_string().contains(reason)),
                    "{reason}"
                );
            }
            assert!(prepare_native_3dm_document(&source).is_err());
        }
    }

    #[test]
    #[ignore = "requires independently authored public V7/V8 parent-chain fixtures and sha256sum"]
    fn independently_authored_v7_v8_independence_respects_ancestor_visibility_and_locking() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_PARENT_CHAIN_DIR")
                .expect("parent fixture directory"),
        );
        for v in [7, 8] {
            for name in ["normal-chain", "hidden-parent", "locked-parent"] {
                let bytes = std::fs::read(dir.join(format!("{name}-v{v}.3dm"))).unwrap();
                let sha = sha_fixture(&bytes).unwrap();
                let reference = open_native_3dm_local_reference(bytes).unwrap();
                let (owner, _) = reference.standard_text_owner_counts().next().unwrap();
                let view = reference.peek_archive_local_geometry(owner.id).unwrap();
                assert_eq!(view.layer_index, 1);
                let leaf = reference.layer_ids[&1];
                let root = reference.layer_ids[&0];
                let r = reference.verify_archive_local_selection_independence(
                    &ArchiveLocalIndependentSelectionRequest {
                        object_id: owner.id,
                        expected_layer_id: leaf,
                        expected_unit: Native3dmReferenceLengthUnit::Millimetres,
                        expected_source_sha256: sha,
                    },
                    sha_fixture,
                );
                if name == "normal-chain" {
                    let proof = r.unwrap();
                    assert_eq!(proof.layer_chain_leaf_to_root(), &[leaf, root]);
                    assert_eq!(proof.prepare_polyline().unwrap().layer(), (1, leaf));
                } else {
                    assert!(
                        matches!(r, Err(ref e) if e.to_string().contains("hidden or locked layer"))
                    );
                }
            }
        }
    }
}
