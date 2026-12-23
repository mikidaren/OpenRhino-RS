//! Source-retaining, process-local native 3DM references. Not a document,
//! checkpoint, writer, provider payload or geometry admission route.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Native3dmLocalReferenceOwner {
    pub kind: Native3dmUserStringOwner,
    /// Native layer UUID, or object attribute UUID for either object scope.
    pub id: [u8; 16],
}

/// No Serde, Debug or Clone on this type. The original archive stays intact;
/// plugin/user tables may be present but are not interpreted or executed.
/// Standard strings are only accessible through the explicit local accessor.
pub struct Native3dmLocalReference {
    pub(super) original: Vec<u8>,
    pub(super) source_index: reference_source_index::ReferenceSourceIndex,
    strings: Native3dmStandardUserStrings,
    coverage: Native3dmTableCoverage,
    pub(super) layer_ids: BTreeMap<i32, [u8; 16]>,
    pub(super) layer_names: BTreeMap<i32, String>,
}

impl Native3dmLocalReference {
    pub fn archive_version(&self) -> u32 {
        self.strings.archive_version
    }

    /// Redacted table coverage contains no keys, values or raw plugin payload.
    pub fn table_coverage(&self) -> &Native3dmTableCoverage {
        &self.coverage
    }

    pub fn standard_text_owner_counts(
        &self,
    ) -> impl Iterator<Item = (Native3dmLocalReferenceOwner, usize)> + '_ {
        self.strings.lists.iter().map(|row| {
            (
                Native3dmLocalReferenceOwner {
                    kind: row.owner,
                    id: row.owner_id,
                },
                row.entry_count,
            )
        })
    }

    /// Local UI only; do not pass these strings to a model or a telemetry sink.
    /// Owner identity is explicit; labels and geometry UUIDs are not aliases.
    pub fn local_standard_text(
        &self,
        owner: Native3dmLocalReferenceOwner,
    ) -> Option<&[(String, String)]> {
        self.strings
            .lists
            .iter()
            .find(|row| row.owner == owner.kind && row.owner_id == owner.id)
            .map(Native3dmUserStringList::local_entries)
    }

    pub(super) fn standard_attribute_text_lists(
        &self,
    ) -> impl Iterator<Item = &Native3dmUserStringList> {
        self.strings
            .lists
            .iter()
            .filter(|row| row.owner == Native3dmUserStringOwner::ObjectAttributes)
    }

    /// Returns precisely the opened bytes, not a generated 3DM or an edited
    /// archive. For persistence, retain these bytes and re-open them anew.
    pub fn into_original_archive(self) -> Vec<u8> {
        self.original
    }
}

/// Host-only local entry. Caller supplies already selected bytes (not a
/// provider path or claim). Strict user string owner/CRC rules still apply.
/// Unknown opaque tables are inventoried, quarantined in the unchanged source
/// and confer no eligibility for strict document import or publication.
pub fn open_native_3dm_local_reference(bytes: Vec<u8>) -> R<Native3dmLocalReference> {
    let (strings, layers) = standard_user_strings::read_standard_strings_and_layers(&bytes)?;
    let coverage = inspect_native_3dm_table_coverage(&bytes)?;
    if strings.archive_version != coverage.archive_version {
        return Err(bad("native reference coverage version mismatch"));
    }
    let layer_ids = layers.iter().map(|layer| (layer.index, layer.id)).collect();
    let source_index = reference_source_index::ReferenceSourceIndex::build(&bytes, &layer_ids)?;
    Ok(Native3dmLocalReference {
        original: bytes,
        source_index,
        strings,
        coverage,
        layer_ids,
        layer_names: layers
            .into_iter()
            .map(|layer| (layer.index, layer.name))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires independent public McNeel V7/V8 fixtures"]
    fn independent_v7_v8_local_reference_keeps_exact_archive_and_owner_strings() {
        let line_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("Line fixture directory"),
        );
        let surface_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR")
                .expect("NURBS fixture directory"),
        );
        for v in [7, 8] {
            for (path, kind, key) in [
                (
                    line_dir.join(format!("v{v}-layer.3dm")),
                    Native3dmUserStringOwner::Layer,
                    "tomo.compat.layer",
                ),
                (
                    line_dir.join(format!("v{v}-geometry.3dm")),
                    Native3dmUserStringOwner::Geometry,
                    "tomo.compat.geometry",
                ),
                (
                    line_dir.join(format!("v{v}-attributes.3dm")),
                    Native3dmUserStringOwner::ObjectAttributes,
                    "tomo.compat.attributes",
                ),
                (
                    surface_dir.join(format!("NurbsSurface-v{v}-geometry.3dm")),
                    Native3dmUserStringOwner::Geometry,
                    "tomo.sample.geometry",
                ),
                (
                    surface_dir.join(format!("NurbsSurface-v{v}-attributes.3dm")),
                    Native3dmUserStringOwner::ObjectAttributes,
                    "tomo.sample.attributes",
                ),
            ] {
                let source = std::fs::read(path).unwrap();
                let local = open_native_3dm_local_reference(source.clone()).unwrap();
                assert_eq!(local.archive_version(), v * 10);
                assert!(local
                    .table_coverage()
                    .focus_tables
                    .iter()
                    .any(|t| t.type_code == 0x10000017 && !t.empty));
                let owners: Vec<_> = local.standard_text_owner_counts().collect();
                assert_eq!(owners.len(), 1);
                let (owner, count) = owners[0];
                assert_eq!(owner.kind, kind);
                assert_eq!(count, 1);
                assert_ne!(owner.id, [0; 16]);
                let expected = vec![(key.to_string(), "测试 𝄞 café".to_string())];
                assert_eq!(local.local_standard_text(owner), Some(expected.as_slice()));
                let wrong_scope = if kind == Native3dmUserStringOwner::Geometry {
                    Native3dmUserStringOwner::ObjectAttributes
                } else {
                    Native3dmUserStringOwner::Geometry
                };
                assert!(local
                    .local_standard_text(Native3dmLocalReferenceOwner {
                        kind: wrong_scope,
                        id: owner.id,
                    })
                    .is_none());
                assert!(!serde_json::to_string(local.table_coverage())
                    .unwrap()
                    .contains(key));
                let retained = local.into_original_archive();
                assert!(retained == source);
                let cold = open_native_3dm_local_reference(retained).unwrap();
                assert_eq!(cold.local_standard_text(owner), Some(expected.as_slice()));
                assert!(prepare_native_3dm_document(&source).is_err());
            }
        }
    }

    #[test]
    fn local_reference_refuses_a_malformed_archive_at_intake() {
        assert!(open_native_3dm_local_reference(b"not a native archive".to_vec()).is_err());
    }
}
