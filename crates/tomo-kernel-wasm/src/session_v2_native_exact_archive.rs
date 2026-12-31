//! Native-only codec for exact ordinary .tomo archives. No filesystem writes,
//! renderer command, or implicit upgrade. A native host must publish the
//! entire archive atomically before it installs a prepared edit.
//!
//! Receipts describe what was committed, not what geometry is still present.
//! Undo and divergent ordinary edits may retire their outputs. Like the managed
//! store, the codec detects inconsistent records, not a coordinated rewrite
//! of an app-owned file.
use super::{
    reviewed_source::{NativeReviewedCadSource, ReviewedSourceFrame, IMPORT_REVISION},
    safe_revision, uuid, valid_id, NativeLinearArrayProvenance, NativeProjectError,
    NativeProjectRequestIdentity, NativeProjectResolution, NativeProjectTerminal, Result,
    MAX_ARCHIVE_BYTES, MAX_MANAGED_ENVELOPE_BYTES, MAX_REQUESTS,
};
use crate::session_v2_checkpoint::{bounded_json, JournaledSessionV2};
use serde::{
    de::{value::MapAccessDeserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use serde_json::value::RawValue;
use std::{collections::BTreeSet, fmt, marker::PhantomData};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelChangeV2, KernelOutputV2, KernelReplyV2};

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
enum Schema {
    #[serde(rename = "tomo3d.project.kernel-session/2")]
    V2,
    #[serde(rename = "tomo3d.project.kernel-session/3")]
    V3,
    #[serde(rename = "tomo3d.project.kernel-session/4")]
    V4,
}

/// Validated checkpoint and app-owned historical request ledger. Decoding a
/// legacy file is read-only. A successful decode does not install a document.
/// Only the checked constructor admits on-disk bytes.
///
/// ```compile_fail
/// use tomo_kernel_wasm::session_v2::native_project::exact_archive::NativeExactProjectArchive;
/// let _: NativeExactProjectArchive = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone)]
pub struct NativeExactProjectArchive(ArchiveFrame);

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ArchiveFrame {
    app: String,
    schema_version: Schema,
    kernel_revision: u64,
    kernel_checkpoint: String,
    project_metadata: Box<RawValue>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_ledger"
    )]
    native_ai: Option<Ledger>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_reviewed_source"
    )]
    reviewed_cad_source: Option<ReviewedSourceFrame>,
    // Opaque, host-validated IFC source attachments. The CAD kernel is not a
    // second source parser; the desktop verifies SHA and native mapping.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with="present_ifc_sources")]
    ifc_sources: Option<Box<RawValue>>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Ledger {
    project_id: String,
    generation: u64,
    #[serde(deserialize_with = "bounded_rows")]
    requests: Vec<ArchiveReceipt>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ArchiveReceipt {
    #[serde(deserialize_with = "named")]
    identity: NativeProjectRequestIdentity,
    #[serde(deserialize_with = "terminal")]
    terminal: NativeProjectTerminal,
}

fn invalid<T>() -> Result<T> {
    Err(NativeProjectError::InvalidProject)
}

impl NativeExactProjectArchive {
    pub(super) fn from_live_checkpoint(
        project_id: &str,
        revision: u64,
        checkpoint: String,
        metadata_json: &str,
    ) -> Result<Self> {
        if !uuid(project_id) || !safe_revision(revision) || checkpoint.len() > MAX_ARCHIVE_BYTES {
            return invalid();
        }
        let archive = Self(ArchiveFrame {
            app: "TOMO3D".into(),
            schema_version: Schema::V3,
            kernel_revision: revision,
            kernel_checkpoint: checkpoint,
            project_metadata: checked_metadata(metadata_json)?,
            native_ai: Some(Ledger {
                project_id: project_id.into(),
                generation: 0,
                requests: Vec::new(),
            }),
            reviewed_cad_source: None,
            ifc_sources: None,
        });
        archive.verify_checkpoint()?;
        Ok(archive)
    }

    /// /2 and /3 remain unchanged. /4 adds an independently verified historic
    /// source receipt, never a binding of edited geometry to that source.
    /// Verify the kernel checkpoint without installing it in the live registry.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        strict_json(bytes, MAX_MANAGED_ENVELOPE_BYTES)?;
        let Named(frame) = serde_json::from_slice::<Named<ArchiveFrame>>(bytes)
            .map_err(|_| NativeProjectError::InvalidProject)?;
        if frame.app != "TOMO3D"
            || (frame.schema_version != Schema::V2) != frame.native_ai.is_some()
            || (frame.schema_version == Schema::V4) != frame.reviewed_cad_source.is_some()
        {
            return invalid();
        }
        let archive = Self(frame);
        metadata(archive.project_metadata_json())?;
        archive.verify_checkpoint()?;
        if let Some(source) = archive.reviewed_cad_source()? {
            if archive.revision() < IMPORT_REVISION
                || archive.native_generation() == Some(0)
                || (archive.revision() == IMPORT_REVISION
                    && archive.checkpoint() != source.original_checkpoint())
                || archive.0.native_ai.as_ref().is_some_and(|ledger| {
                    ledger
                        .requests
                        .iter()
                        .any(|row| row.terminal.receipt.revision <= IMPORT_REVISION)
                })
            {
                return invalid();
            }
            source.stage("native-reviewed-source-check")?;
        }
        Ok(archive)
    }

    pub fn revision(&self) -> u64 {
        self.0.kernel_revision
    }
    pub fn checkpoint(&self) -> &str {
        &self.0.kernel_checkpoint
    }
    /// Preserve metadata JSON, including unmodified number spellings.
    /// The ordinary project host still owns metadata semantics.
    pub fn project_metadata_json(&self) -> &str {
        self.0.project_metadata.get()
    }
    /// Attachments are passed to the trusted host while inspecting the same
    /// archived generation as the checkpoint/metadata. No filesystem path.
    pub fn ifc_sources_json(&self) -> Option<&str> {
        self.0.ifc_sources.as_ref().map(|raw|raw.get())
    }

    pub(super) fn with_ifc_sources(mut self, sources: Option<&str>) -> Result<Self> {
        // Omission preserves previously admitted sources during every ordinary
        // and native edit. Replacing requires explicit validated host data.
        if let Some(raw) = sources {
            strict_json(raw.as_bytes(), MAX_MANAGED_ENVELOPE_BYTES)?;
            let source = RawValue::from_string(raw.into()).map_err(|_|NativeProjectError::InvalidProject)?;
            if !is_source_array(source.get()) { return invalid(); }
            self.0.ifc_sources=Some(source);
        }
        Ok(self)
    }

    pub fn project_id(&self) -> Option<&str> {
        self.0.native_ai.as_ref().map(|l| l.project_id.as_str())
    }
    pub fn native_generation(&self) -> Option<u64> {
        self.0.native_ai.as_ref().map(|l| l.generation)
    }

    /// Native-only original source evidence. For an edited archive these
    /// bindings still describe the import snapshot, not the current head.
    pub fn reviewed_cad_source(&self) -> Result<Option<NativeReviewedCadSource>> {
        self.0
            .reviewed_cad_source
            .as_ref()
            .map(ReviewedSourceFrame::restore)
            .transpose()
    }

    pub(super) fn with_reviewed_cad_source(
        &self,
        source: &NativeReviewedCadSource,
    ) -> Result<Self> {
        let metadata = self.project_metadata_json();
        if self.0.schema_version != Schema::V3
            || self.revision() != 0
            || !pristine_import_metadata(metadata)
        {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        let mut next = self.next(
            IMPORT_REVISION,
            source.original_checkpoint(),
            self.0.project_metadata.clone(),
        )?;
        next.0.schema_version = Schema::V4;
        next.0.reviewed_cad_source = Some(ReviewedSourceFrame::capture(source)?);
        Ok(next)
    }

    pub(super) fn has_terminal_document(&self, document_id: &str) -> bool {
        self.0.native_ai.as_ref().is_some_and(|l| {
            l.requests
                .iter()
                .any(|r| r.terminal.original_document_id == document_id)
        })
    }

    /// Preserve the /2 checkpoint and metadata when the trusted host explicitly
    /// adopts it. The caller owns the path, project UUID and generation CAS.
    pub fn adopt_v2(&self, project_id: &str) -> Result<Self> {
        if !uuid(project_id) || self.0.schema_version != Schema::V2 {
            return invalid();
        }
        let mut adopted = self.clone();
        adopted.0.schema_version = Schema::V3;
        adopted.0.native_ai = Some(Ledger {
            project_id: project_id.into(),
            generation: 0,
            requests: Vec::new(),
        });
        Ok(adopted)
    }

    /// Build bytes for one same-file publication. Never modify the source
    /// project or silently down-convert a ledger-bearing archive to /2.
    pub fn encode_v3(&self) -> Result<Vec<u8>> {
        if self.0.schema_version != Schema::V3 {
            return invalid();
        }
        self.encode_native()
    }

    pub(super) fn encode_native(&self) -> Result<Vec<u8>> {
        if self.0.schema_version == Schema::V2 {
            return invalid();
        }
        bounded_json(&self.0, MAX_MANAGED_ENVELOPE_BYTES)
            .map(String::into_bytes)
            .ok_or(NativeProjectError::InvalidProject)
    }

    /// Only look up an already recorded outcome; absence does not grant
    /// permission to replay the request.
    pub fn resolve(&self, key: &NativeProjectRequestIdentity) -> Result<NativeProjectResolution> {
        NativeProjectRequestIdentity::new(&key.request_id, &key.fingerprint)?;
        let row = self.0.native_ai.as_ref().and_then(|l| {
            l.requests
                .iter()
                .find(|r| r.identity.request_id == key.request_id)
        });
        match row {
            Some(r) if &r.identity != key => Err(NativeProjectError::RequestConflict),
            Some(r) => Ok(NativeProjectResolution::Committed(r.terminal.clone())),
            None => Ok(NativeProjectResolution::Unknown),
        }
    }

    /// Advance the saved ordinary checkpoint without weakening or replaying
    /// AI history. Undo/Redo advance the revision just like any other edit.
    pub fn with_ordinary_checkpoint(
        &self,
        revision: u64,
        checkpoint: &str,
        metadata_json: &str,
    ) -> Result<Self> {
        if revision < self.revision()
            || (revision == self.revision() && checkpoint != self.checkpoint())
        {
            return invalid();
        }
        let next = self.next(revision, checkpoint, checked_metadata(metadata_json)?)?;
        next.verify_checkpoint()?;
        Ok(next)
    }

    /// Build a candidate only from the actual receipt and checkpoint passed to
    /// the trusted native commit callback. The caller verifies the live lease,
    /// intent and project generation and publishes these bytes in that callback.
    pub fn with_committed_request(
        &self,
        checkpoint: &str,
        identity: NativeProjectRequestIdentity,
        terminal: NativeProjectTerminal,
    ) -> Result<Self> {
        self.with_commit(
            checkpoint,
            identity,
            terminal,
            self.0.project_metadata.clone(),
            false,
        )
    }

    /// Only the bound native store uses this entry point. Its durable callback
    /// owns an actual kernel candidate, which may contain unsaved ordinary
    /// edits between the file revision and the confirmed receipt base.
    pub(super) fn with_trusted_live_commit(
        &self,
        checkpoint: &str,
        identity: NativeProjectRequestIdentity,
        terminal: NativeProjectTerminal,
        metadata_json: &str,
    ) -> Result<Self> {
        self.with_commit(
            checkpoint,
            identity,
            terminal,
            checked_metadata(metadata_json)?,
            true,
        )
    }

    fn with_commit(
        &self,
        checkpoint: &str,
        identity: NativeProjectRequestIdentity,
        terminal: NativeProjectTerminal,
        metadata: Box<RawValue>,
        allow_unsaved_base: bool,
    ) -> Result<Self> {
        if self.resolve(&identity)? != NativeProjectResolution::Unknown {
            return Err(NativeProjectError::AlreadyCommitted);
        }
        let base = terminal.receipt.base_revision;
        if base < self.revision() || (!allow_unsaved_base && base != self.revision()) {
            return Err(NativeProjectError::StaleGeneration);
        }
        let mut next = self.next(terminal.receipt.revision, checkpoint, metadata)?;
        let ledger = next
            .0
            .native_ai
            .as_mut()
            .ok_or(NativeProjectError::InvalidProject)?;
        if ledger.requests.len() == MAX_REQUESTS {
            return Err(NativeProjectError::LedgerFull);
        }
        ledger.requests.push(ArchiveReceipt { identity, terminal });
        next.verify_checkpoint()?;
        Ok(next)
    }

    fn next(&self, revision: u64, checkpoint: &str, metadata: Box<RawValue>) -> Result<Self> {
        if !safe_revision(revision) || checkpoint.len() > MAX_ARCHIVE_BYTES {
            return invalid();
        }
        let mut ledger = self
            .0
            .native_ai
            .clone()
            .ok_or(NativeProjectError::InvalidProject)?;
        ledger.generation = ledger
            .generation
            .checked_add(1)
            .filter(|&g| safe_revision(g))
            .ok_or(NativeProjectError::InvalidProject)?;
        Ok(Self(ArchiveFrame {
            app: self.0.app.clone(),
            schema_version: self.0.schema_version,
            kernel_revision: revision,
            kernel_checkpoint: checkpoint.into(),
            project_metadata: metadata,
            native_ai: Some(ledger),
            reviewed_cad_source: self.0.reviewed_cad_source.clone(),
            ifc_sources: self.0.ifc_sources.clone(),
        }))
    }

    fn verify_checkpoint(&self) -> Result<()> {
        strict_json(self.checkpoint().as_bytes(), MAX_ARCHIVE_BYTES)?;
        let session = JournaledSessionV2::restore("native-exact-archive-check", self.checkpoint())
            .map_err(|_| NativeProjectError::InvalidProject)?;
        if !safe_revision(self.revision()) || session.session().revision() != self.revision() {
            return invalid();
        }
        let Some(ledger) = &self.0.native_ai else {
            return Ok(());
        };
        if !uuid(&ledger.project_id)
            || !safe_revision(ledger.generation)
            || ledger.generation < ledger.requests.len() as u64
        {
            return invalid();
        }
        let mut ids = BTreeSet::new();
        let mut last_revision = 0;
        for row in &ledger.requests {
            NativeProjectRequestIdentity::new(&row.identity.request_id, &row.identity.fingerprint)?;
            let terminal = &row.terminal;
            let receipt = &terminal.receipt;
            let KernelOutputV2::Edited { change } = &receipt.output else {
                return invalid();
            };
            if !ids.insert(&row.identity.request_id)
                || !valid_id(&terminal.original_document_id)
                || receipt.base_revision.checked_add(1) != Some(receipt.revision)
                || receipt.revision <= last_revision
                || receipt.revision > self.revision()
                || !terminal
                    .linear_array
                    .as_ref()
                    .is_none_or(|r| r.matches_change(change))
                || !valid_change(change)
            {
                return invalid();
            }
            last_revision = receipt.revision;
            // Only a head receipt describes the current snapshot; older ones
            // deliberately survive edits, Undo and branch truncation.
            if receipt.revision == self.revision()
                && (change
                    .upserted
                    .iter()
                    .any(|id| session.session().entity(id).is_none())
                    || change
                        .removed
                        .iter()
                        .any(|id| session.session().entity(id).is_some())
                    || terminal
                        .linear_array
                        .as_ref()
                        .is_some_and(|r| !r.matches_checkpoint(&session)))
            {
                return invalid();
            }
        }
        Ok(())
    }
}

fn valid_change(change: &KernelChangeV2) -> bool {
    let unique = |ids: &[EntityIdV2]| {
        ids.iter()
            .all(|id| !id.0.trim().is_empty() && !id.0.chars().any(char::is_control))
            && ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
    };
    unique(&change.upserted) && unique(&change.removed) && {
        let upserted: BTreeSet<_> = change.upserted.iter().collect();
        change.removed.iter().all(|id| !upserted.contains(id))
    }
}

// This first import path is deliberately not Append, Merge, or project
// replacement. Layer settings are kept byte-for-byte; refuse authored
// blueprint, annotations, sheet and other nonempty project-level content.
fn pristine_import_metadata(json: &str) -> bool {
    let Ok(serde_json::Value::Object(meta)) = serde_json::from_str(json) else {
        return false;
    };
    let empty = |value: &serde_json::Value| value.as_array().is_some_and(Vec::is_empty);
    let blueprint_empty = meta
        .get("blueprint")
        .and_then(|b| b.as_object())
        .is_some_and(|b| {
            b.len() == 2 && b.get("nodes").is_some_and(empty) && b.get("wires").is_some_and(empty)
        });
    blueprint_empty
        && meta.iter().all(|(key, value)| match key.as_str() {
            "app" | "schemaVersion" | "name" | "savedAt" | "activeLayer" | "layers"
            | "blueprint" => true,
            _ => empty(value) || value.is_null(),
        })
}

fn checked_metadata(json: &str) -> Result<Box<RawValue>> {
    strict_json(json.as_bytes(), 64 * 1024 * 1024)?;
    metadata(json)?;
    RawValue::from_string(json.into()).map_err(|_| NativeProjectError::InvalidProject)
}

// The native envelope frames ordinary metadata but never reserializes it.
// Follow the exact v2 renderer's field allowlist and mandatory shapes. The
// ordinary loader must still validate metadata semantics when it adopts it.
fn metadata(json: &str) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Meta {
        app: String,
        schema_version: u64,
        #[serde(rename = "savedAt")]
        _saved_at: String,
        #[serde(rename = "name")]
        _name: String,
        #[serde(rename = "activeLayer")]
        _active_layer: String,
        #[serde(rename = "layers")]
        _layers: Vec<IgnoredAny>,
        meshes: Vec<IgnoredAny>,
        curves: Vec<IgnoredAny>,
        #[serde(rename = "blueprint", deserialize_with = "named")]
        _blueprint: Blueprint,
        #[serde(flatten)]
        other: std::collections::BTreeMap<String, IgnoredAny>,
    }
    #[derive(Deserialize)]
    struct Blueprint {
        #[serde(rename = "nodes")]
        _nodes: Vec<IgnoredAny>,
        #[serde(rename = "wires")]
        _wires: Vec<IgnoredAny>,
    }
    let Named(meta) = serde_json::from_str::<Named<Meta>>(json)
        .map_err(|_| NativeProjectError::InvalidProject)?;
    if meta.app != "TOMO3D"
        || meta.schema_version != 2
        || !meta.meshes.is_empty()
        || !meta.curves.is_empty()
        || meta.other.keys().any(|key| {
            !matches!(
                key.as_str(),
                "commentGroups"
                    | "annotations"
                    | "layoutSheet"
                    | "namedViews"
                    | "cplane"
                    | "lights"
                    | "displayMode"
                    | "options"
                    | "sunStudy"
                    | "layerStates"
                    | "referenceImages"
                    | "environment"
            )
        })
    {
        return invalid();
    }
    Ok(())
}

// Serde permits arrays for ordinary struct derives. Require named records
// at new archive boundaries without altering the shared kernel wire format.
struct Named<T>(T);
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Map<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Map<T> {
            type Value = Named<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named exact-archive record")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Named)
            }
        }
        d.deserialize_map(Map(PhantomData))
    }
}
fn named<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> std::result::Result<T, D::Error> {
    Named::<T>::deserialize(d).map(|v| v.0)
}
fn present_ledger<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Ledger>, D::Error> {
    named(d).map(Some)
}
fn is_source_array(raw:&str)->bool {
    let raw=raw.trim();
    raw.starts_with('[') && raw.ends_with(']') && !raw[1..raw.len()-1].trim().is_empty()
}
fn present_ifc_sources<'de,D:Deserializer<'de>>(d:D)->std::result::Result<Option<Box<RawValue>>,D::Error>{
    let raw=Box::<RawValue>::deserialize(d)?;
    if !is_source_array(raw.get()) { return Err(D::Error::custom("invalid IFC source attachments")); }
    Ok(Some(raw))
}

fn present_reviewed_source<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<ReviewedSourceFrame>, D::Error> {
    named(d).map(Some)
}
fn bounded_rows<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<ArchiveReceipt>, D::Error> {
    struct Rows;
    impl<'de> Visitor<'de> for Rows {
        type Value = Vec<ArchiveReceipt>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "at most {MAX_REQUESTS} committed requests")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            while rows.len() < MAX_REQUESTS {
                match seq.next_element::<Named<ArchiveReceipt>>()? {
                    Some(Named(row)) => rows.push(row),
                    None => return Ok(rows),
                }
            }
            if seq.next_element::<IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("request ledger exceeds its entry limit"));
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows)
}
fn terminal<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<NativeProjectTerminal, D::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Terminal {
        original_document_id: String,
        receipt: Named<Receipt>,
        #[serde(default, deserialize_with = "present_relation")]
        linear_array: Option<NativeLinearArrayProvenance>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Receipt {
        base_revision: u64,
        revision: u64,
        output: Edited,
    }
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum Edited {
        Edited {
            #[serde(deserialize_with = "named")]
            change: KernelChangeV2,
        },
    }
    let Terminal {
        original_document_id,
        receipt: Named(receipt),
        linear_array,
    } = named(d)?;
    let Edited::Edited { change } = receipt.output;
    Ok(NativeProjectTerminal {
        original_document_id,
        receipt: KernelReplyV2 {
            base_revision: receipt.base_revision,
            revision: receipt.revision,
            output: KernelOutputV2::Edited { change },
        },
        linear_array,
    })
}
fn present_relation<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<NativeLinearArrayProvenance>, D::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Relation {
        source: EntityIdV2,
        destinations: Vec<EntityIdV2>,
        world_step: Named<Step>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Step {
        x: f64,
        y: f64,
        z: f64,
    }
    let Relation {
        source,
        destinations,
        world_step: Named(step),
    } = named(d)?;
    Ok(Some(NativeLinearArrayProvenance {
        source,
        destinations,
        world_step: Vec3::new(step.x, step.y, step.z),
    }))
}

// Inspect every JSON object, including metadata not interpreted by this codec.
// Skip values without materializing geometry or normalizing float spellings.
fn strict_json(bytes: &[u8], max_bytes: usize) -> Result<()> {
    struct Check;
    impl<'de> Deserialize<'de> for Check {
        fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            d.deserialize_any(Check)
        }
    }
    impl<'de> Visitor<'de> for Check {
        type Value = Self;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("strict JSON")
        }
        fn visit_bool<E>(self, _: bool) -> std::result::Result<Self, E> {
            Ok(self)
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<Self, E> {
            Ok(self)
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<Self, E> {
            Ok(self)
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<Self, E> {
            Ok(self)
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<Self, E> {
            Ok(self)
        }
        fn visit_unit<E>(self) -> std::result::Result<Self, E> {
            Ok(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Self, A::Error> {
            while seq.next_element::<Check>()?.is_some() {}
            Ok(self)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Self, A::Error> {
            let mut keys = BTreeSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if keys.len() >= 65_536 || !keys.insert(key) {
                    return Err(A::Error::custom("duplicate or excessive object keys"));
                }
                map.next_value::<Check>()?;
            }
            Ok(self)
        }
    }
    if bytes.len() > max_bytes {
        return invalid();
    }
    serde_json::from_slice::<Check>(bytes)
        .map(|_| ())
        .map_err(|_| NativeProjectError::InvalidProject)
}

#[cfg(test)]
#[path = "session_v2_native_exact_archive_tests.rs"]
mod tests;
