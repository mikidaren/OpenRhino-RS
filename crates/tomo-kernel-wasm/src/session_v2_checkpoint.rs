//! Native Rust history checkpoints; legacy replay is read-only compatibility.
use crate::persistence_limits::MAX_LEGACY_REPLAY_BYTES;
pub(crate) use crate::persistence_limits::MAX_HISTORY_CHECKPOINT_BYTES as MAX_ARCHIVE_BYTES;
use serde::{Deserialize, Serialize};
use std::{fmt, io};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelMutationReceiptKindV2, KernelOutputV2, KernelReplyV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
};

#[path = "session_v2_read_delta.rs"]
mod read_delta;
use read_delta::{GraphRows, ReadDelta, ReadDeltaJournal};

const SCHEMA: &str = "tomo.session-replay/1";
// Keep the desktop portable-project framing limit in project_storage.rs aligned.
const MAX_ENTRIES: usize = 32_768;
const MAX_RECORD_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug)]
pub(crate) enum ReplayErrorV2 {
    UnsupportedArchive,
    InvalidArchive,
    IncompatibleRevision(u64),
    Unavailable,
}
impl fmt::Display for ReplayErrorV2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedArchive => f.write_str("unsupported exact replay archive schema"),
            Self::InvalidArchive => f.write_str("invalid exact replay archive"),
            Self::IncompatibleRevision(n) => write!(f, "kernel cannot reproduce exact analytic revision {n}"),
            Self::Unavailable => f.write_str("exact replay exceeds its safe persistence boundary"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    schema: String,
    revision: u64,
    #[serde(deserialize_with = "bounded_entries")]
    entries: Vec<Entry>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    // Keep inner exact JSON opaque to intermediaries and their number parsers.
    command: String,
    witness: String,
}
fn bounded_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Entry>, D::Error> {
    struct Entries;
    impl<'de> serde::de::Visitor<'de> for Entries {
        type Value = Vec<Entry>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "at most {MAX_ENTRIES} exact replay records")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut entries = Vec::new();
            while entries.len() < MAX_ENTRIES {
                match seq.next_element::<Entry>()? {
                    Some(e) => entries.push(e),
                    None => return Ok(entries),
                }
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("too many exact replay records"));
            }
            Ok(entries)
        }
    }
    d.deserialize_seq(Entries)
}
pub(crate) struct JournaledSessionV2 {
    session: KernelSessionV2,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) native_incarnation: std::sync::Arc<()>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) managed: bool,
    /// An ordinary document may carry one typed native draft without making
    /// the document read-only to ordinary editor commands.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) native_preview: Option<tomo_nurbs::brep::v2::command::PreviewLeaseV2>,
    read_deltas: ReadDeltaJournal,
    copy_receipt: Option<(String, u64)>,
    mutation_receipt: Option<(String, u64, KernelMutationReceiptKindV2)>,
}

impl JournaledSessionV2 {
    pub(crate) fn new(namespace: &str) -> Result<Self, KernelSessionErrorV2> {
        Ok(Self::from_session(KernelSessionV2::new(namespace)?))
    }

    fn from_session(session: KernelSessionV2) -> Self {
        Self {
            session,
            #[cfg(not(target_arch = "wasm32"))]
            native_incarnation: std::sync::Arc::new(()),
            #[cfg(not(target_arch = "wasm32"))]
            managed: false,
            #[cfg(not(target_arch = "wasm32"))]
            native_preview: None,
            read_deltas: ReadDeltaJournal::default(),
            copy_receipt: None,
            mutation_receipt: None,
        }
    }

    pub(crate) fn session(&self) -> &KernelSessionV2 { &self.session }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn native_preview_is_live(&self) -> bool {
        self.native_preview.as_ref().is_some_and(|lease| self.session.active_preview() == Some(lease))
    }

    pub(crate) fn read_changes_since(&self, base_revision: u64) -> Option<ReadDelta<'_>> {
        self.read_deltas.since(base_revision, self.session.revision())
    }

    pub(crate) fn execute_at(
        &mut self, expected: u64, command: KernelCommandV2,
    ) -> Result<KernelReplyV2, KernelSessionErrorV2> {
        let had_graph = self.session.document_graph().is_some();
        let graph_rows = GraphRows::classify(&command);
        let reply = self.session.execute_at(expected, command)?;
        self.read_deltas.record(&reply, had_graph != self.session.document_graph().is_some(), graph_rows);
        Ok(reply)
    }

    pub(crate) fn execute_copy_summary_at(
        &mut self, expected: u64, command: KernelCommandV2, receipt_id: String,
    ) -> Result<KernelReplyV2, KernelSessionErrorV2> {
        let had_graph = self.session.document_graph().is_some();
        let graph_rows = GraphRows::classify(&command);
        let reply = self.session.execute_copy_batch_summary_at(expected, command)?;
        self.read_deltas.record(&reply, had_graph != self.session.document_graph().is_some(), graph_rows);
        if reply.revision == expected + 1 {
            self.copy_receipt = Some((receipt_id, reply.revision));
        }
        Ok(reply)
    }

    pub(crate) fn copy_receipt_at(
        &self, revision: u64, id: &str, include_lineage: bool,
    ) -> Option<KernelReplyV2> {
        let (actual_id, actual_revision) = self.copy_receipt.as_ref()?;
        if actual_id != id || *actual_revision != revision { return None; }
        let change = self.session.latest_committed_change_at(revision, include_lineage)?;
        Some(KernelReplyV2 {
            base_revision: revision.checked_sub(1)?,
            revision,
            output: KernelOutputV2::Edited { change },
        })
    }

    pub(crate) fn execute_mutation_summary_at(
        &mut self,
        expected: u64,
        command: KernelCommandV2,
        receipt_id: String,
        kind: KernelMutationReceiptKindV2,
    ) -> Result<KernelReplyV2, KernelSessionErrorV2> {
        let had_graph = self.session.document_graph().is_some();
        let graph_rows = GraphRows::classify(&command);
        let reply = self.session.execute_mutation_summary_at(expected, command)?;
        self.read_deltas.record(&reply, had_graph != self.session.document_graph().is_some(), graph_rows);
        if reply.revision == expected + 1 {
            self.mutation_receipt = Some((receipt_id, reply.revision, kind));
        }
        Ok(reply)
    }

    pub(crate) fn mutation_receipt_at(
        &self,
        revision: u64,
        id: &str,
        kind: KernelMutationReceiptKindV2,
        include_lineage: bool,
    ) -> Option<KernelReplyV2> {
        let (actual_id, actual_revision, actual_kind) = self.mutation_receipt.as_ref()?;
        if actual_id != id || *actual_revision != revision || *actual_kind != kind { return None; }
        let change = self.session.latest_mutation_change_at(revision, kind, include_lineage)?;
        Some(KernelReplyV2 {
            base_revision: revision.checked_sub(1)?,
            revision,
            output: KernelOutputV2::Edited { change },
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn commit_preview_with_checkpoint_at<E>(
        &mut self,
        expected: u64,
        lease: &tomo_nurbs::brep::v2::command::PreviewLeaseV2,
        persist: impl FnOnce(&str, &KernelReplyV2) -> Result<(), E>,
    ) -> Result<Result<KernelReplyV2, E>, KernelSessionErrorV2> {
        let had_graph = self.session.document_graph().is_some();
        let result = self.session.commit_preview_with_checkpoint_at(expected, lease, persist)?;
        if let Ok(reply) = &result {
            self.read_deltas.record(reply, had_graph != self.session.document_graph().is_some(), None);
        }
        Ok(result)
    }

    /// Native trusted owner only. A staged imported graph is a single pending
    /// history edit; no serialization or public WASM command is introduced.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn preview_native_document_append(
        &mut self,
        owner: String,
        expected: u64,
        source: &KernelSessionV2,
    ) -> Result<KernelReplyV2, KernelSessionErrorV2> {
        self.session.preview_append_document_at(owner, expected, source)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn preview_native_document_append_roots(
        &mut self,
        owner: String,
        expected: u64,
        source: &KernelSessionV2,
        roots: &crate::session_v2::native_review_pin::NativeAppendRootSelectionV2,
    ) -> Result<(KernelReplyV2, tomo_nurbs::brep::v2::session_document::DocumentGraphV2), KernelSessionErrorV2> {
        self.session.preview_append_document_roots_at(
            owner,
            expected,
            source,
            &roots.root_object_ids,
            &roots.root_instance_ids,
        )
    }
    pub(crate) fn install_dxf_graph(&mut self, graph:tomo_nurbs::brep::v2::session_document::DocumentGraphV2,
        entities:Vec<tomo_nurbs::brep::v2::command::KernelEntityV2>)->Result<KernelReplyV2,KernelSessionErrorV2>{
        let reply=self.session.import_document_atomic_at(0,graph,entities)?;
        self.read_deltas.record(&reply,true,None);Ok(reply)
    }

    pub(crate) fn bake_blueprint_exact(&mut self, expected: u64, raw: &str) -> Result<KernelReplyV2, String> {
        let had_graph = self.session.document_graph().is_some();
        let reply = crate::blueprint_exact_v2::bake_exact_blueprint(&mut self.session, expected, raw)?;
        self.read_deltas.record(&reply, had_graph != self.session.document_graph().is_some(), None);
        Ok(reply)
    }

    pub(crate) fn checkpoint(&self) -> Result<String, ReplayErrorV2> {
        let mut sink = BoundedJson::new(MAX_ARCHIVE_BYTES);
        self.session.write_checkpoint_json(&mut sink).map_err(|_| ReplayErrorV2::Unavailable)?;
        sink.into_string().ok_or(ReplayErrorV2::Unavailable)
    }

    /// The caller reserves a fresh namespace only after complete validation.
    pub(crate) fn restore(namespace: &str, input: &str) -> Result<Self, ReplayErrorV2> {
        if input.len() > MAX_ARCHIVE_BYTES { return Err(ReplayErrorV2::Unavailable); }
        // Canonical native archives begin with the schema field. The native
        // import below still strictly parses and validates every field, record,
        // geometry and history edit; only the redundant ignored-value scan
        // is skipped. Unordered and legacy replay envelopes use the old probe.
        if input.strip_prefix(r#"{"schema":"tomo.session-history/"#)
            .is_some_and(|rest| matches!(rest.as_bytes(), [b'1'..=b'8', b'"', ..]))
        {
            let session=KernelSessionV2::import_checkpoint_json(namespace,input)
                .map_err(|_|ReplayErrorV2::InvalidArchive)?;
            return Ok(Self::from_session(session));
        }
        #[derive(Deserialize)]
        struct Header { schema: String }
        let header: Header = serde_json::from_str(input).map_err(|_| ReplayErrorV2::InvalidArchive)?;
        match header.schema.as_str() {
            "tomo.session-history/1" | "tomo.session-history/2"
            | "tomo.session-history/3" | "tomo.session-history/4"
            | "tomo.session-history/5" | "tomo.session-history/6"
            | "tomo.session-history/7" | "tomo.session-history/8" => {
                let session = KernelSessionV2::import_checkpoint_json(namespace, input)
                    .map_err(|_| ReplayErrorV2::InvalidArchive)?;
                return Ok(Self::from_session(session));
            }
            SCHEMA => {},
            _ => return Err(ReplayErrorV2::UnsupportedArchive),
        }
        if input.len() > MAX_LEGACY_REPLAY_BYTES { return Err(ReplayErrorV2::Unavailable); }
        let archive: Archive = serde_json::from_str(input).map_err(|_| ReplayErrorV2::InvalidArchive)?;
        if archive.schema != SCHEMA { return Err(ReplayErrorV2::UnsupportedArchive); }
        if archive.entries.len() > MAX_ENTRIES || archive.revision != archive.entries.len() as u64 {
            return Err(ReplayErrorV2::InvalidArchive);
        }
        let mut doc = Self::new(namespace).map_err(|_| ReplayErrorV2::InvalidArchive)?;
        for entry in archive.entries {
            let r = doc.session.revision() + 1;
            if entry.command.len() > MAX_RECORD_BYTES || entry.witness.len() > MAX_RECORD_BYTES {
                return Err(ReplayErrorV2::Unavailable);
            }
            let command = serde_json::from_str::<KernelCommandV2>(&entry.command)
                .map_err(|_| ReplayErrorV2::InvalidArchive)?;
            if !replayable(&command) { return Err(ReplayErrorV2::InvalidArchive); }
            let reply = doc.session.execute_at(r - 1, command)
                .map_err(|_| ReplayErrorV2::IncompatibleRevision(r))?;
            if reply.revision != r || doc.witness(&reply).as_deref() != Some(&entry.witness) {
                return Err(ReplayErrorV2::IncompatibleRevision(r));
            }
        }
        Ok(doc)
    }

    fn witness(&self, reply: &KernelReplyV2) -> Option<String> {
        let KernelOutputV2::Edited { change } = &reply.output else { return None };
        let records = change.upserted.iter().map(|id| self.session.entity(id).map(|e| (id, e)))
            .collect::<Option<Vec<_>>>()?;
        // The receipt describes removals, allocations and topology evolution.
        // Every modified entity is compared without re-parsing its float bits.
        bounded_json(&(reply, self.session.history_depths(), records), MAX_RECORD_BYTES)
    }
}

fn replayable(command: &KernelCommandV2) -> bool {
    command.is_mutating()
}
struct BoundedJson {
    bytes: Vec<u8>,
    limit: usize,
}

impl BoundedJson {
    fn new(limit: usize) -> Self { Self { bytes: Vec::new(), limit } }
    fn into_string(self) -> Option<String> { String::from_utf8(self.bytes).ok() }
}
impl io::Write for BoundedJson {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let len = self.bytes.len();
        if data.len() > self.limit - len {
            return Err(io::Error::other("encoded exact record too large"));
        }
        let required = len + data.len();
        let capacity = self.bytes.capacity();
        if required > capacity {
            // Vec's default geometric growth can overshoot a non-power-of-two
            // byte budget. Reserve at most the configured limit and reuse the
            // final owned bytes as the result String.
            let target = capacity.saturating_mul(2).max(4_096).max(required).min(self.limit);
            self.bytes.try_reserve_exact(target - len)
                .map_err(|_| io::Error::other("cannot allocate exact record"))?;
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

pub(crate) fn bounded_json(value: &impl Serialize, limit: usize) -> Option<String> {
    let mut out = BoundedJson::new(limit);
    serde_json::to_writer(&mut out, value).ok()?;
    out.into_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    use tomo_geom::Vec3;

    #[test]
    fn full_history_checkpoint_reopens_both_stacks_and_retired_identity() {
        let mut doc = JournaledSessionV2::new("before").unwrap();
        let line = || KernelCommandV2::Line {
            id: EntityIdV2("a".into()), start: Vec3::new(0., 0., 0.), end: Vec3::new(1., 0., 0.),
        };
        doc.execute_at(0, line()).unwrap();
        doc.execute_at(1, KernelCommandV2::Remove { entity: EntityIdV2("a".into()) }).unwrap();
        doc.execute_at(2, KernelCommandV2::Undo {}).unwrap();

        let archive = doc.checkpoint().unwrap();
        assert!(archive.contains("tomo.session-history/1"), "{archive}");
        let mut opened = JournaledSessionV2::restore("after", &archive).unwrap();
        assert_eq!(opened.session().revision(), 3);
        assert_eq!(opened.session().history_depths(), (1, 1));
        assert!(opened.session().active_preview().is_none());
        assert!(opened.session().entity(&EntityIdV2("a".into())).is_some());
        opened.execute_at(3, KernelCommandV2::Redo {}).unwrap();
        assert!(opened.session().entity(&EntityIdV2("a".into())).is_none());
        assert!(opened.execute_at(4, line()).is_err());
        assert_eq!(opened.session().revision(), 4);
    }

    #[test]
    fn canonical_schema_shortcut_retains_strict_native_archive_admission() {
        let doc=JournaledSessionV2::new("canonical").unwrap();
        let archive=doc.checkpoint().unwrap();
        assert!(archive.starts_with(r#"{"schema":"tomo.session-history/"#));
        let unordered=serde_json::from_str::<serde_json::Value>(&archive).unwrap().to_string();
        assert_eq!(JournaledSessionV2::restore("unordered",&unordered).unwrap().checkpoint().unwrap(),archive);
        let duplicate=archive.replacen(r#"{"schema":"# ,r#"{"schema":"tomo.session-history/1","schema":"#,1);
        assert!(JournaledSessionV2::restore("duplicate",&duplicate).is_err());
        assert!(JournaledSessionV2::restore("truncated",&archive[..archive.len()-1]).is_err());
    }
    #[test]
    fn bounded_writer_keeps_exact_size_and_rejects_growth_before_appending() {
        use std::io::Write as _;
        let mut json = BoundedJson::new(11);
        json.write_all(br#""compact-7""#).unwrap();
        assert_eq!(json.bytes.len(), 11);
        assert!(json.bytes.capacity() <= 11);
        assert!(json.write_all(b"!").is_err());
        assert_eq!(json.into_string().as_deref(), Some(r#""compact-7""#));
    }

    #[test]
    fn v7_checkpoint_adapter_reopens_history_from_the_native_writer() {
        let mut doc = JournaledSessionV2::new("v7-before").unwrap();
        let line = EntityIdV2("v7-line".into());
        doc.execute_at(0, KernelCommandV2::Line {
            id: line.clone(), start: Vec3::new(0.,0.,0.), end: Vec3::new(1.,0.,0.),
        }).unwrap();
        doc.execute_at(1, KernelCommandV2::Undo {}).unwrap();
        let compact = doc.session().export_checkpoint_json_compact().unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&compact).unwrap()["schema"],
            "tomo.session-history/7");
        let mut opened = JournaledSessionV2::restore("v7-cold", &compact).unwrap();
        assert_eq!(opened.session().history_depths(), (0, 1));
        assert!(opened.session().entity(&line).is_none());
        assert_eq!(opened.execute_at(2, KernelCommandV2::Redo {}).unwrap().revision, 3);
        assert!(opened.session().entity(&line).is_some());
        // The bounded adapter's ordinary Save emits the same complete revision
        // as the native export, not a detached/current-only replacement.
        assert_eq!(opened.checkpoint().unwrap(), opened.session().export_checkpoint_json().unwrap());
    }

    #[test]
    fn accepts_legacy_replay_and_rejects_malformed_native_archive() {
        let previous = r#"{"schema":"tomo.session-replay/1","revision":0,"entries":[]}"#;
        let doc = JournaledSessionV2::restore("new", previous).unwrap();
        assert!(doc.checkpoint().unwrap().contains("tomo.session-history/1"));
        let bad = r#"{"schema":"tomo.session-history/1","revision":1}"#;
        assert!(JournaledSessionV2::restore("other", bad).is_err());
    }
    #[test]
    fn legacy_replay_accepts_valid_history_above_previous_record_limit() {
        let mut source = JournaledSessionV2::new("legacy-before").unwrap();
        let id = EntityIdV2("legacy-line".into());
        let entries = (0..4_097).map(|revision| {
            let command = if revision == 0 {
                KernelCommandV2::Line {
                    id: id.clone(), start: Vec3::new(0., 0., 0.), end: Vec3::new(3., 1., 0.),
                }
            } else if revision % 2 == 1 {
                KernelCommandV2::Undo {}
            } else {
                KernelCommandV2::Redo {}
            };
            let json = serde_json::to_string(&command).unwrap();
            let reply = source.execute_at(revision, command).unwrap();
            Entry { command: json, witness: source.witness(&reply).unwrap() }
        }).collect::<Vec<_>>();
        let archive = serde_json::json!({"schema":SCHEMA,"revision":4_097,"entries":entries}).to_string();
        let mut reopened = JournaledSessionV2::restore("legacy-after", &archive).unwrap();
        assert_eq!(reopened.session().revision(), 4_097);
        assert_eq!(reopened.session().history_depths(), (1, 0));
        assert_eq!(source.checkpoint().unwrap(), reopened.checkpoint().unwrap());
        reopened.execute_at(4_097, KernelCommandV2::Undo {}).unwrap();
        assert!(reopened.session().entity(&id).is_none());
        reopened.execute_at(4_098, KernelCommandV2::Redo {}).unwrap();
        assert!(reopened.session().entity(&id).is_some());
    }

    #[test]
    fn legacy_replay_record_parser_enforces_new_limit() {
        let entry = serde_json::json!({"command":"{}","witness":"[]"});
        let mut entries = vec![entry.clone(); MAX_ENTRIES];
        let archive = |entries: &[serde_json::Value]| {
            serde_json::json!({"schema":SCHEMA,"revision":entries.len(),"entries":entries}).to_string()
        };
        assert_eq!(serde_json::from_str::<Archive>(&archive(&entries)).unwrap().entries.len(), MAX_ENTRIES);
        entries.push(entry);
        assert!(serde_json::from_str::<Archive>(&archive(&entries)).is_err());
    }

    #[test]
    fn native_rational_batch_restores_redo_in_fresh_adapter_session() {
        use tomo_nurbs::io_3dm_v2::import_native_3dm_geometry_at;
        let mut before=JournaledSessionV2::new("rational-before").unwrap();
        let data=include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_editable_mm.3dm");
        let (_, reply)=import_native_3dm_geometry_at(data, &mut before.session, 0).unwrap();
        assert_eq!(reply.revision,1);
        let entities=before.session().entities().map(|(id,e)|(id.clone(),e.clone())).collect::<Vec<_>>();
        assert_eq!(entities.len(), 3);
        before.execute_at(1,KernelCommandV2::Undo{}).unwrap();
        let archive=before.checkpoint().unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&archive).unwrap()["schema"],
            "tomo.session-history/2"
        );
        assert!(JournaledSessionV2::restore("wrong-version", &archive.replace(
            "tomo.session-history/2","tomo.session-history/99")).is_err());
        let mut reopened=JournaledSessionV2::restore("rational-cold",&archive).unwrap();
        assert_eq!(reopened.checkpoint().unwrap(),archive);
        assert_eq!(reopened.session().history_depths(),(0,1));
        assert_eq!(reopened.session().entities().count(),0);
        assert_eq!(reopened.execute_at(2,KernelCommandV2::Redo{}).unwrap().revision,3);
        assert_eq!(reopened.session().entities().map(|(id,e)|(id.clone(),e.clone())).collect::<Vec<_>>(),entities);
    }

}
