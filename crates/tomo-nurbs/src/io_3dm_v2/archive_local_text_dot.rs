//! Local source note, never a geometry entity, approval or provider payload.
use super::metadata_inventory::{decode_text_dot, UUID_TEXT_DOT};
use super::*;

pub struct Native3dmTextDotReview<'a> {
    source: &'a Native3dmLocalReference,
    pin: [u8; 32],
    unit_system: u32,
    unrepresented_settings: usize,
}
/// Literal archival annotation. No serde/Debug/Clone; display escaped as
/// literal text in a trusted local pane, never as markup, a prompt or a log.
pub struct ArchiveLocalTextDotNote<'a> {
    pub object_id: [u8; 16],
    pub layer_id: [u8; 16],
    pub layer_index: i32,
    pub local_layer_name: &'a str,
    pub source_sha256: [u8; 32],
    pub unit_system: u32,
    pub source_settings_unrepresented: usize,
    pub archive_point: Vec3,
    pub primary_literal: String,
    pub secondary_literal: String,
    pub stored_font_face: String,
    pub height_points: i32,
    pub display_flags: u32,
    /// Stored attrs flag, not resolved scene or instance visibility.
    pub object_attribute_mode: u8,
}
impl Native3dmLocalReference {
    pub fn begin_archive_local_text_dot_review(
        &self,
        expected: [u8; 32],
        host_sha: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<Native3dmTextDotReview<'_>> {
        if expected == [0; 32] || host_sha(&self.original)? != expected {
            return Err(bad("archive-local annotation source pin mismatch"));
        }
        let (unit_system, unrepresented_settings) = self.archive_local_units_and_settings()?;
        Ok(Native3dmTextDotReview {
            source: self,
            pin: expected,
            unit_system,
            unrepresented_settings,
        })
    }
}
impl<'a> Native3dmTextDotReview<'a> {
    /// Candidate UUID+layer index from immutable ledger, no geometry/visibility inference.
    pub fn candidates(&self) -> impl Iterator<Item = ([u8; 16], i32)> + '_ {
        self.source
            .source_index
            .objects()
            .iter()
            .filter(|o| o.class_id == UUID_TEXT_DOT && o.kind == 8192)
            .map(|o| (o.id, o.layer_index))
    }
    pub fn text_dot(
        &self,
        object_id: [u8; 16],
        expected_layer_id: [u8; 16],
    ) -> R<ArchiveLocalTextDotNote<'a>> {
        let source = self.source;
        let (row, class, attrs) = source
            .source_index
            .checked_object(&source.original, object_id)?;
        if row.class_id != UUID_TEXT_DOT || row.kind != 8192 {
            return Err(unsupported(
                "selected archive object is not a certified TextDot carrier",
            ));
        }
        let index = row.layer_index;
        if expected_layer_id == [0; 16] || source.layer_ids.get(&index) != Some(&expected_layer_id)
        {
            return Err(bad("archive-local annotation layer binding mismatch"));
        }
        let (verified_layer, _) = source
            .source_index
            .checked_layer(&source.original, expected_layer_id)?;
        let local_layer_name = source
            .layer_names
            .get(&index)
            .ok_or_else(|| bad("annotation layer absent"))?;
        if verified_layer.index != index || &verified_layer.name != local_layer_name {
            return Err(bad("archive-local annotation layer evidence changed"));
        }
        let mut a = Read(attrs.data);
        if a.byte()? >> 4 != 2 || a.bytes::<16>()? != object_id || a.i32()? != index {
            return Err(bad("archive-local annotation attributes identity"));
        }
        let attributes = document_metadata::attributes(&mut a)?;
        a.done()?;
        let object_attribute_mode = attributes.mode;
        let mut p = Read(class.data);
        p.expect(0x2fffb)?;
        let d = decode_text_dot(p.expect(CLASS_DATA)?, 1., object_id, index, attributes)?;
        // Known owner extensions were checked strictly at local open.
        // Unknown opaque tables remain quarantined in source, not in this note.
        Ok(ArchiveLocalTextDotNote {
            object_id,
            layer_id: expected_layer_id,
            layer_index: index,
            local_layer_name,
            source_sha256: self.pin,
            unit_system: self.unit_system,
            source_settings_unrepresented: self.unrepresented_settings,
            archive_point: d.archive_point,
            primary_literal: d.primary,
            secondary_literal: d.secondary,
            stored_font_face: d.font_face,
            height_points: d.height_points,
            display_flags: d.display_flags,
            object_attribute_mode,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn hex<const N: usize>(s: &str) -> [u8; N] {
        assert_eq!(s.len(), 2 * N);
        std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
    }
    #[test]
    fn actual_v7_v8_source_notes_are_local_not_native_geometry() {
        let fixtures: [(&[u8], &str, &str, &str); 2] = [
            (
                include_bytes!("j2_fixtures/rhino-mm-v7-dirty.3dm"),
                "1a16a2b0636be1c25af31a9b412e919292de1ed72db2848bf431080aa119e21f",
                "f3fb895cb4dc44e6b3addf43f7b17cd7",
                "e426723f122a4fff99991bcc0d6af747",
            ),
            (
                include_bytes!("j2_fixtures/rhino-mm-v8-dirty.3dm"),
                "1117687561ec5ddfe1b3b128eb15226542852e9f6a87b5eacd757048b39a290d",
                "408de4bfc1764a72974660ced4354df6",
                "483d89d3763b4d94b455233dda7299f5",
            ),
        ];
        for (bytes, pin, id, layer) in fixtures {
            assert!(read_native_3dm(bytes).is_err());
            let source = open_native_3dm_local_reference(bytes.to_vec()).unwrap();
            let (pin, id, layer) = (hex::<32>(pin), hex::<16>(id), hex::<16>(layer));
            // Test-only pinned byte equality oracle; production requires real host hashing.
            let known = |got: &[u8]| {
                if got == bytes {
                    Ok(pin)
                } else {
                    Err(bad("unknown public fixture bytes"))
                }
            };
            assert!(source
                .begin_archive_local_text_dot_review([255; 32], known)
                .is_err());
            let review = source
                .begin_archive_local_text_dot_review(pin, known)
                .unwrap();
            assert_eq!(review.candidates().collect::<Vec<_>>(), vec![(id, 0)]);
            assert!(review.text_dot(id, [255; 16]).is_err());
            let note = review.text_dot(id, layer).unwrap();
            assert_eq!(note.source_sha256, pin);
            assert_eq!(note.archive_point, Vec3::new(1000., 2000., 3000.));
            assert_eq!(
                (note.unit_system, note.height_points, note.display_flags),
                (2, 16, 0)
            );
            assert_eq!(
                (
                    &*note.primary_literal,
                    &*note.secondary_literal,
                    &*note.stored_font_face
                ),
                ("主注记", "Second", "Arial")
            );
            assert!(note.source_settings_unrepresented > 0);
            assert!(source
                .table_coverage()
                .focus_tables
                .iter()
                .any(|t| t.type_code == 0x10000017 && !t.empty));
            assert!(source.peek_archive_local_geometry(id).is_err());
            assert_eq!(source.into_original_archive(), bytes);
        }
    }
    fn host_sha(b: &[u8]) -> R<[u8; 32]> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let mut p = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(b).unwrap();
        let o = p.wait_with_output().unwrap();
        assert!(o.status.success());
        Ok(hex(std::str::from_utf8(&o.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()))
    }
    #[test]
    #[ignore = "requires independently authored public TextDot V7/V8 source fixtures; real host SHA"]
    fn independently_authored_literal_text_dot_known_extensions_and_empty_stored_font() {
        let dir = std::path::PathBuf::from(std::env::var_os("TOMO3D_TEXTDOT_PUBLIC_DIR").unwrap());
        let fixtures = [
            (
                "TextDot-v7-clean.3dm",
                "35380768cc3eab47a85718ea9d9e5122f197d3927766da5c11497204b3f7e997",
                "9aaae5800fd24cd0af017be3fdf78308",
                "e5d76c2e9c9148a782351c25d60afee5",
            ),
            (
                "TextDot-v7-attributes.3dm",
                "84a3b58140f1e1bc0b51138cab57e171e81c3e2978bf3155a89217deb779e234",
                "1c046106587a48ec87793fe16aecea24",
                "96d4aa62981c4158973467c6ef56a137",
            ),
            (
                "TextDot-v7-geometry.3dm",
                "a4ca64c962ea449e97e5380b32d9036dda7078d2218b1d8b858faad4ada9516f",
                "9e9cc63caaeb41b899220dfee46cd986",
                "1d5c3a85811047bea7fe24e0096ce68f",
            ),
            (
                "TextDot-v8-clean.3dm",
                "799574f2698980afbad4e19de4982118652171d0b0d9d96fc6f452456defe6b7",
                "cc021b1ec1fd4b7ca046db8d1af7d100",
                "d3b17f27456e450498d5042b2592d235",
            ),
            (
                "TextDot-v8-attributes.3dm",
                "def2b66e84eac3356c03195f074900267dda3527a56d2527f923e557d4e91e39",
                "4f5dc06c54f549fbb3589de0c0d26e29",
                "7a5a2b8cea544a90a43bf54b8c35bd55",
            ),
            (
                "TextDot-v8-geometry.3dm",
                "e391671385b8bbd225be23201f6e0700a5480b09bbb75aa0d236edf0b8a601d4",
                "0bc70fa932a14878b9a32536d3e509e4",
                "dc0734fde03246028b79c0c22b3fc883",
            ),
        ];
        for (name, pin, id, layer) in fixtures {
            let original = std::fs::read(dir.join(name)).unwrap();
            let (pin, id, layer) = (hex::<32>(pin), hex::<16>(id), hex::<16>(layer));
            assert_eq!(host_sha(&original).unwrap(), pin);
            let source = open_native_3dm_local_reference(original.clone()).unwrap();
            let review = source
                .begin_archive_local_text_dot_review(pin, host_sha)
                .unwrap();
            assert_eq!(review.candidates().collect::<Vec<_>>(), vec![(id, 0)]);
            let note = review.text_dot(id, layer).unwrap();
            assert_eq!(note.archive_point, Vec3::new(1., 2., 3.));
            assert_eq!(
                (note.unit_system, note.height_points, note.display_flags),
                (4, 14, 0)
            );
            assert_eq!(
                (
                    &*note.primary_literal,
                    &*note.secondary_literal,
                    &*note.stored_font_face
                ),
                ("点 café", "", "")
            );
            assert!(source
                .table_coverage()
                .focus_tables
                .iter()
                .any(|t| t.type_code == 0x10000017 && !t.empty));
            assert!(source.peek_archive_local_geometry(id).is_err());
            if name == "TextDot-v7-clean.3dm" {
                let (_, class, attrs) = source
                    .source_index
                    .checked_object(&source.original, id)
                    .unwrap();
                let mut attr = Read(attrs.data);
                attr.byte().unwrap();
                attr.bytes::<16>().unwrap();
                attr.i32().unwrap();
                let attributes = document_metadata::attributes(&mut attr).unwrap();
                attr.done().unwrap();
                let mut cr = Read(class.data);
                cr.expect(0x2fffb).unwrap();
                let data = cr.expect(CLASS_DATA).unwrap();
                assert_eq!(data.data.len(), 59);
                for (offset, replacement, recalc, expected) in [
                    (0usize, vec![0x12], true, "TextDot record version"),
                    (33, vec![0x00, 0xdc], true, "invalid native metadata UTF16"),
                    (51, vec![0x10], true, "TextDot display flag"),
                    (33, vec![0x00], false, "chunk CRC mismatch"),
                ] {
                    let mut d = data.data.to_vec();
                    d[offset..offset + replacement.len()].copy_from_slice(&replacement);
                    let crc = if recalc { Some(crc32(&[&d])) } else { data.crc };
                    let res = decode_text_dot(
                        Chunk {
                            tag: data.tag,
                            value: data.value,
                            data: &d,
                            crc,
                        },
                        1.,
                        id,
                        0,
                        attributes.clone(),
                    );
                    assert!(
                        match res {
                            Err(BrepV2Error::InvalidParameter { reason, .. }) => reason == expected,
                            Err(BrepV2Error::UnsupportedInterchange(reason)) =>
                                reason.ends_with(expected),
                            _ => false,
                        },
                        "malformed public annotation did not categorically refuse"
                    );
                }
            }
            assert_eq!(source.into_original_archive(), original);
        }
    }
    #[test]
    #[ignore = "trusted local manifest and source pins; aggregate only, no original text output"]
    fn local_manifest_annotations_and_unbound_members_aggregate() {
        let root =
            std::path::PathBuf::from(std::env::var_os("TOMO3D_LOCAL_ROLE_BINDING_DIR").unwrap())
                .canonicalize()
                .unwrap();
        let mp = root.join("manifest.json");
        let manifest_bytes = std::fs::read(&mp).unwrap();
        assert!(manifest_bytes.len() <= 256 * 1024);
        let pin = std::env::var("TOMO3D_N20_LOCAL_MANIFEST_SHA256").unwrap();
        assert!(
            host_sha(&manifest_bytes).unwrap() == hex::<32>(&pin),
            "annotation manifest pin mismatch"
        );
        let m: serde_json::Value = serde_json::from_slice(&manifest_bytes).unwrap();
        assert_eq!(m["schema"], "tomoai.original-model-sidecar/1");
        let items = m["items"].as_array().unwrap();
        assert!((1..=8).contains(&items.len()));
        let mut totals = BTreeMap::<&'static str, usize>::new();
        let bump = |t: &mut BTreeMap<&'static str, usize>, k: &'static str, n: usize| {
            *t.entry(k).or_insert(0) += n
        };
        for item in items {
            let n = std::path::Path::new(item["model_file"].as_str().unwrap());
            let leaf = n.file_name().unwrap();
            assert!(
                n == std::path::Path::new(leaf),
                "local annotation asset path scope"
            );
            let path = root.join(leaf);
            assert!(path.symlink_metadata().unwrap().file_type().is_file());
            assert!(path.canonicalize().unwrap().parent() == Some(root.as_path()));
            let bytes = std::fs::read(&path).unwrap();
            assert!(!bytes.is_empty() && bytes.len() <= 64 * 1024 * 1024);
            assert_eq!(
                bytes.len() as u64,
                item["verification"]["bytes"].as_u64().unwrap()
            );
            let sha = host_sha(&bytes).unwrap();
            assert!(
                sha == hex(item["verification"]["sha256"].as_str().unwrap()),
                "annotation source pin mismatch"
            );
            let source = open_native_3dm_local_reference(bytes.clone()).unwrap();
            let claims: Vec<_> = item["role_layers"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(r, l)| ArchiveRoleLayerClaim {
                    role: r,
                    exact_layer_name: l.as_str().unwrap(),
                })
                .collect();
            let evidence = source
                .bind_archive_local_role_layers(&claims, sha, host_sha)
                .unwrap();
            let unbound = evidence.unbound_members().unwrap();
            assert_eq!(unbound.len(), evidence.unbound_object_count());
            bump(&mut totals, "unbound_total", unbound.len());
            let uids: BTreeSet<_> = unbound.iter().map(|u| u.object_id).collect();
            for u in unbound {
                bump(
                    &mut totals,
                    match u.kind {
                        Native3dmRoleObjectKind::TextDot => "unbound_text_dot",
                        Native3dmRoleObjectKind::LineCurve
                        | Native3dmRoleObjectKind::PolylineCurve
                        | Native3dmRoleObjectKind::NurbsSurface => "unbound_geometry_carrier",
                        _ => "unbound_other_carrier",
                    },
                    1,
                );
            }
            let review = source
                .begin_archive_local_text_dot_review(sha, host_sha)
                .unwrap();
            let candidates: Vec<_> = review.candidates().collect();
            assert_eq!(
                candidates.len() as u64,
                item["verification"]["geometry_types"]["TextDot"]
                    .as_u64()
                    .unwrap_or(0)
            );
            for (id, index) in candidates {
                bump(&mut totals, "text_dot_candidates", 1);
                let layer = source.layer_ids[&index];
                match review.text_dot(id, layer) {
                    Ok(note) => {
                        assert!(
                            note.object_id == id
                                && note.layer_id == layer
                                && note.source_sha256 == sha,
                            "annotation source identity changed"
                        );
                        bump(&mut totals, "text_dot_local_literal_ok", 1);
                        if uids.contains(&id) {
                            bump(&mut totals, "unbound_text_dot_literal_ok", 1);
                        }
                    }
                    Err(_) => bump(&mut totals, "text_dot_local_literal_refused", 1),
                }
                assert!(source.peek_archive_local_geometry(id).is_err());
            }
            assert!(
                source.into_original_archive() == bytes && std::fs::read(&path).unwrap() == bytes,
                "annotation source changed"
            );
            bump(&mut totals, "source_files_unchanged", 1);
        }
        println!("n20_local_annotation_aggregate {:?}", totals);
    }
}
