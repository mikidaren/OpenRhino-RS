//! Bounded replay of exact analytic Rust revisions. This is deliberately not
//! a portable kernel snapshot: incompatible evaluators must refuse cold-open.
use serde::{Deserialize, Serialize};
use std::{fmt, io};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelOutputV2, KernelReplyV2, PreviewLeaseV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
};

const SCHEMA: &str = "tomo.session-replay/1";
const MAX_ENTRIES: usize = 4_096;
pub(crate) const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
const MAX_RECORD_BYTES: usize = 8 * 1024 * 1024;
const OUTER_ALLOWANCE: usize = 256;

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

#[derive(Serialize)]
struct ArchiveRef<'a> {
    schema: &'a str,
    revision: u64,
    entries: &'a [Entry],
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
#[derive(Default)]
struct Journal {
    entries: Vec<Entry>,
    bytes: usize,
}

pub(crate) struct JournaledSessionV2 {
    session: KernelSessionV2,
    journal: Option<Journal>,
    staged: Option<(PreviewLeaseV2, KernelCommandV2)>,
}

impl JournaledSessionV2 {
    pub(crate) fn new(namespace: &str) -> Result<Self, KernelSessionErrorV2> {
        Ok(Self { session: KernelSessionV2::new(namespace)?, journal: Some(Journal::default()), staged: None })
    }
    pub(crate) fn session(&self) -> &KernelSessionV2 { &self.session }

    pub(crate) fn execute_at(
        &mut self, expected: u64, command: KernelCommandV2,
    ) -> Result<KernelReplyV2, KernelSessionErrorV2> {
        let mut tracked = if self.journal.is_some() {
            match &command {
                KernelCommandV2::Preview { edit, .. } => Some(edit.as_ref().clone()),
                KernelCommandV2::CommitPreview { lease } => self.staged.as_ref()
                    .filter(|(current, _)| current == lease).map(|(_, edit)| edit.clone()),
                other if replayable(other) => Some(other.clone()),
                _ => None,
            }
        } else { None };
        let reply = self.session.execute_at(expected, command)?;
        if let KernelOutputV2::Preview { lease, .. } = &reply.output {
            self.staged = tracked.take().map(|edit| (lease.clone(), edit));
        } else if self.session.active_preview().is_none() {
            self.staged = None;
        }
        if reply.revision != reply.base_revision {
            if let Some(mut journal) = self.journal.take() {
                // Never publish a partial file if normalization or limits fail.
                if tracked.and_then(|c| self.record(&reply, &c)).is_some_and(|e| journal.push(e)) {
                    self.journal = Some(journal);
                }
            }
        }
        Ok(reply)
    }

    pub(crate) fn checkpoint(&self) -> Result<String, ReplayErrorV2> {
        let j = self.journal.as_ref().ok_or(ReplayErrorV2::Unavailable)?;
        let revision = self.session.revision();
        if j.entries.len() as u64 != revision { return Err(ReplayErrorV2::Unavailable); }
        bounded_json(&ArchiveRef { schema: SCHEMA, revision, entries: &j.entries }, MAX_ARCHIVE_BYTES)
            .ok_or(ReplayErrorV2::Unavailable)
    }

    /// The caller reserves a fresh namespace only after complete validation.
    pub(crate) fn restore(namespace: &str, input: &str) -> Result<Self, ReplayErrorV2> {
        if input.len() > MAX_ARCHIVE_BYTES { return Err(ReplayErrorV2::Unavailable); }
        let archive: Archive = serde_json::from_str(input).map_err(|_| ReplayErrorV2::InvalidArchive)?;
        if archive.schema != SCHEMA { return Err(ReplayErrorV2::UnsupportedArchive); }
        if archive.entries.len() > MAX_ENTRIES || archive.revision != archive.entries.len() as u64 {
            return Err(ReplayErrorV2::InvalidArchive);
        }
        let mut doc = Self::new(namespace).map_err(|_| ReplayErrorV2::InvalidArchive)?;
        let mut journal = Journal::default();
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
            if !journal.push(entry) { return Err(ReplayErrorV2::Unavailable); }
        }
        doc.journal = Some(journal);
        Ok(doc)
    }

    fn record(&self, reply: &KernelReplyV2, command: &KernelCommandV2) -> Option<Entry> {
        if !replayable(command) { return None; }
        let command = bounded_json(command, MAX_RECORD_BYTES)?;
        let decoded: KernelCommandV2 = serde_json::from_str(&command).ok()?;
        if bounded_json(&decoded, MAX_RECORD_BYTES).as_deref() != Some(&command) { return None; }
        Some(Entry { command, witness: self.witness(reply)? })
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

impl Journal {
    fn push(&mut self, entry: Entry) -> bool {
        if self.entries.len() >= MAX_ENTRIES { return false; }
        let Some(encoded) = bounded_json(&entry, MAX_RECORD_BYTES) else { return false };
        let bytes = self.bytes + encoded.len() + 1;
        if bytes + OUTER_ALLOWANCE > MAX_ARCHIVE_BYTES { return false; }
        self.bytes = bytes;
        self.entries.push(entry);
        true
    }
}
fn replayable(command: &KernelCommandV2) -> bool {
    use KernelCommandV2::*;
    match command {
        Box { .. } | Cylinder { .. } | Sphere { .. } | Cone { .. } | Line { .. }
        | ImportBrep { .. } | ImportStep { .. } | Remove { .. } | SetPlacement { .. }
        | Move { .. } | Rotate { .. } | Scale1d { .. } | Scale2d { .. } | Scale3d { .. }
        | Mirror { .. } | Copy { .. } | OffsetFace { .. } | PushPull { .. } | MoveEdge { .. }
        | Cap { .. } | SplitPlane { .. } | Undo {} | Redo {} => true,
        Preview { .. } | CommitPreview { .. } | CancelPreview { .. } | ExportStep { .. }
        | MassProperties { .. } | PlanarQuery { .. } | Distance { .. } => false,
    }
}
fn bounded_json(value: &impl Serialize, limit: usize) -> Option<String> {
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
