//! Portable IFC source attachments. Geometry remains in the native checkpoint;
//! this module checks stored exact UTF-8 bytes and the historical root inventory.
use serde::{
    de::{value::MapAccessDeserializer, MapAccess, Visitor},
    Deserialize, Deserializer,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt;

const WORKBENCH_IFC_BYTES: usize = 32 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    schema: String,
    source_utf8: String,
    sha256: String,
    original_sha256: String,
    root_ids: Vec<String>,
    imported_revision: u64,
}

// JSON arrays are not interchangeable with named source rows. Derive alone
// accepts positional tuples for structs, unlike the portable front-end reader.
struct NamedSource(Source);
impl<'de> Deserialize<'de> for NamedSource {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = NamedSource;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("named IFC source attachment")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Source::deserialize(MapAccessDeserializer::new(map)).map(NamedSource)
            }
        }
        d.deserialize_map(Named)
    }
}

fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}
fn checked(sources: &[NamedSource], revision: u64) -> bool {
    let mut hashes = BTreeSet::new();
    let mut roots = BTreeSet::new();
    !sources.is_empty()
        && sources.iter().all(|NamedSource(source)| {
            let bytes = source.source_utf8.as_bytes();
            source.schema == "tomo3d.ifc-source/1"
                && !bytes.is_empty()
                && bytes.len() <= WORKBENCH_IFC_BYTES
                && valid_hash(&source.sha256)
                && valid_hash(&source.original_sha256)
                && hashes.insert(source.sha256.as_str())
                && source.sha256
                    == Sha256::digest(bytes)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                && source.imported_revision > 0
                && source.imported_revision <= revision
                && !source.root_ids.is_empty()
                && source.root_ids.windows(2).all(|w| w[0] < w[1])
                && source
                    .root_ids
                    .iter()
                    .all(|id| valid_uuid(id) && roots.insert(id.as_str()))
        })
}

/// Only called when the portable framing has a named ifcSources field. The
/// checkpoint and unrelated metadata are skipped without a second DOM.
pub(crate) fn validate_portable(raw: &[u8], revision: u64) -> bool {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Attachments {
        ifc_sources: Vec<NamedSource>,
    }
    serde_json::from_slice::<Attachments>(raw).is_ok_and(|a| checked(&a.ifc_sources, revision))
}

pub(crate) fn validate_managed(raw: &str, revision: u64) -> bool {
    raw.len() <= tomo_kernel_wasm::persistence_limits::MAX_EXACT_PROJECT_ENVELOPE_BYTES
        && serde_json::from_str::<Vec<NamedSource>>(raw)
            .is_ok_and(|sources| checked(&sources, revision))
}
