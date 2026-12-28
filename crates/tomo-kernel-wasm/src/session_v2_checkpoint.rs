//! Native Rust history checkpoints; legacy replay is read-only compatibility.
use serde::{Deserialize, Serialize};
use std::{fmt, io};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelOutputV2, KernelReplyV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
};

#[path = "session_v2_read_delta.rs"]
mod read_delta;
use read_delta::{GraphRows, ReadDelta, ReadDeltaJournal};

const SCHEMA: &str = "tomo.session-replay/1";
const MAX_ENTRIES: usize = 4_096;
// Native document checkpoints can carry a large editable Block graph + history.
// Legacy replay retains its independent existing record/aggregate budget.
pub(crate) const MAX_ARCHIVE_BYTES: usize = 128 * 1024 * 1024;
const MAX_LEGACY_REPLAY_BYTES: usize = 64 * 1024 * 1024;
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
        let archive = self.session.export_checkpoint_json().map_err(|_| ReplayErrorV2::Unavailable)?;
        if archive.len() > MAX_ARCHIVE_BYTES { return Err(ReplayErrorV2::Unavailable); }
        Ok(archive)
    }

    /// The caller reserves a fresh namespace only after complete validation.
    pub(crate) fn restore(namespace: &str, input: &str) -> Result<Self, ReplayErrorV2> {
        if input.len() > MAX_ARCHIVE_BYTES { return Err(ReplayErrorV2::Unavailable); }
        #[derive(Deserialize)]
        struct Header { schema: String }
        let header: Header = serde_json::from_str(input).map_err(|_| ReplayErrorV2::InvalidArchive)?;
        match header.schema.as_str() {
            "tomo.session-history/1" | "tomo.session-history/2"
            | "tomo.session-history/3" | "tomo.session-history/4" | "tomo.session-history/5" | "tomo.session-history/6" => {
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
pub(crate) fn bounded_json(value: &impl Serialize, limit: usize) -> Option<String> {
    struct Sink(Vec<u8>, usize);
    impl io::Write for Sink {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if data.len() > self.1 - self.0.len() {
                return Err(io::Error::other("encoded exact record too large"));
            }
            self.0.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }
    let mut out = Sink(Vec::new(), limit);
    serde_json::to_writer(&mut out, value).ok()?;
    String::from_utf8(out.0).ok()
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
    fn accepts_legacy_replay_and_rejects_malformed_native_archive() {
        let previous = r#"{"schema":"tomo.session-replay/1","revision":0,"entries":[]}"#;
        let doc = JournaledSessionV2::restore("new", previous).unwrap();
        assert!(doc.checkpoint().unwrap().contains("tomo.session-history/1"));
        let bad = r#"{"schema":"tomo.session-history/1","revision":1}"#;
        assert!(JournaledSessionV2::restore("other", bad).is_err());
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
