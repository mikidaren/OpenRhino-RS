//! Prepare a real committed archive from the exact live preview, without publishing
//! that edit until a trusted native owner confirms the checkpoint transaction.
use super::{
    advance, BrepV2Error, EntityEdit, KernelOutputV2, KernelReplyV2, KernelSessionV2,
    PreviewLeaseV2, Result,
};

impl KernelSessionV2 {
    /// Commit the same prepared edit displayed by this live preview, not a
    /// re-executed command. The callback receives the post-commit checkpoint and
    /// its exactly correlated native receipt while the live session is exclusively
    /// borrowed. A kernel error never calls it. A storage error leaves the original
    /// lease, document, history, and revision intact.
    ///
    /// Only a trusted owner should use this seam: it must atomically persist the
    /// checkpoint together with any request/relationship metadata before returning
    /// success. If publication of the on-disk file is uncertain, it must freeze
    /// writes and reconcile that original transaction, not retry the lease.
    pub fn commit_preview_with_checkpoint_at<E>(
        &mut self,
        expected_revision: u64,
        lease: &PreviewLeaseV2,
        persist: impl FnOnce(&str, &KernelReplyV2) -> std::result::Result<(), E>,
    ) -> Result<std::result::Result<KernelReplyV2, E>> {
        self.commit_preview_with_encoder_at(
            expected_revision, lease, Self::export_checkpoint_json, persist,
        )
    }

    /// Same native transaction and lease semantics, but let a version-pinned
    /// file carrier choose its supported encoding explicitly. The automatic
    /// product saver above stays independent of the carrier protocol.
    pub fn commit_preview_with_carrier_checkpoint_at<E>(
        &mut self,
        expected_revision: u64,
        lease: &PreviewLeaseV2,
        compact: bool,
        persist: impl FnOnce(&str, &KernelReplyV2) -> std::result::Result<(), E>,
    ) -> Result<std::result::Result<KernelReplyV2, E>> {
        self.commit_preview_with_encoder_at(
            expected_revision,
            lease,
            if compact { Self::export_checkpoint_json_compact } else { Self::export_checkpoint_json_legacy },
            persist,
        )
    }

    /// Keep the explicit reservation-derived carrier when an existing /8
    /// file workflow publishes a durable successor, even for a small project.
    pub fn commit_preview_with_derived_checkpoint_at<E>(
        &mut self,
        expected_revision: u64,
        lease: &PreviewLeaseV2,
        persist: impl FnOnce(&str, &KernelReplyV2) -> std::result::Result<(), E>,
    ) -> Result<std::result::Result<KernelReplyV2, E>> {
        self.commit_preview_with_encoder_at(
            expected_revision, lease, Self::export_checkpoint_json_derived_reservations, persist,
        )
    }

    fn commit_preview_with_encoder_at<E>(
        &mut self,
        expected_revision: u64,
        lease: &PreviewLeaseV2,
        encode: fn(&Self) -> Result<String>,
        persist: impl FnOnce(&str, &KernelReplyV2) -> std::result::Result<(), E>,
    ) -> Result<std::result::Result<KernelReplyV2, E>> {
        self.check_revision(expected_revision)?;
        let edit = self.match_preview(lease)?.edit.clone();
        let revision = advance(expected_revision)?;
        let mut candidate = self.detached_candidate();
        let reply = KernelReplyV2 {
            base_revision: expected_revision,
            revision,
            output: candidate.commit(edit, revision),
        };
        let checkpoint = encode(&candidate)?;
        if let Err(error) = persist(&checkpoint, &reply) {
            return Ok(Err(error));
        }
        // No fallible geometry, file, or lease operation follows persistence.
        self.adopt_candidate(candidate);
        Ok(Ok(reply))
    }

    fn detached_candidate(&self)->Self {
        // The candidate is not externally accessible. Clone the indexes and
        // journal entries, but share all immutable exact entity and graph data.
        Self {
            session: self.session.clone(),
            revision: self.revision,
            preview_generation: self.preview_generation,
            entities: self.entities.clone(),
            allocated: self.allocated.clone(),
            allocated_topology: self.allocated_topology.clone(),
            undo: self.undo.clone(),
            redo: Vec::new(), // A successful new edit must abandon the redo branch.
            preview: None,
            document: self.document.clone(),
            allocated_document: self.allocated_document.clone(),
            stroke_index: Default::default(),
            document_mutation_seen: self.document_mutation_seen,
        }
    }

    fn adopt_candidate(&mut self,mut candidate:Self) {
        candidate.stroke_index=std::mem::take(&mut self.stroke_index);
        candidate.stroke_index.changed(&candidate.undo.last().expect("prepared committed edit").records);
        *self=candidate;
    }

    /// Check the real encoded size of the exact pending copy before
    /// publication. Stream into a bounded counter, never retain another
    /// full checkpoint String or publish and undo on a failed check.
    pub(super) fn commit_copy_with_checkpoint_budget(
        &mut self, edit:EntityEdit, revision:u64, include_lineage:bool, byte_limit:usize,
    )->Result<KernelOutputV2> {
        let mut candidate=self.detached_candidate();
        let output=candidate.commit_with_lineage(edit,revision,include_lineage);
        let mut sink=CheckpointByteCount { remaining:byte_limit, exceeded:false };
        let written=candidate.write_checkpoint_json(&mut sink);
        if sink.exceeded {
            return Err(BrepV2Error::InvalidParameter {
                field:"copy project history",
                reason:"The copies would exceed the native save budget. Use fewer destinations or a separate project.".into(),
            }.into());
        }
        written?;
        self.adopt_candidate(candidate);
        Ok(output)
    }

}

struct CheckpointByteCount {
    remaining:usize,
    exceeded:bool,
}
impl std::io::Write for CheckpointByteCount {
    fn write(&mut self,bytes:&[u8])->std::io::Result<usize> {
        if bytes.len()>self.remaining {
            self.exceeded=true;
            return Err(std::io::Error::other("native project checkpoint byte budget"));
        }
        self.remaining-=bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self)->std::io::Result<()> { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::super::session_batch_types::{
        BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2,
    };
    use super::super::{KernelCommandV2, KernelOutputV2, KernelSessionErrorV2, KernelSessionV2};
    use crate::brep::v2::{
        command::{EntityIdV2, PreviewLeaseV2},
        BodyId, RigidPlacement,
    };
    use serde_json::{json, Value};
    use std::{
        fs::{self, File},
        io::{self, Write},
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };
    use tomo_geom::{Plane, Vec3};

    fn fixture() -> (KernelSessionV2, PreviewLeaseV2, EntityIdV2) {
        let make_box = |id: &str| KernelCommandV2::Box {
            id: BodyId(id.into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 2.,
            depth: 3.,
            height: 4.,
        };
        let mut session = KernelSessionV2::new("durable/original").unwrap();
        session.execute(make_box("source")).unwrap();
        let KernelOutputV2::Preview { lease, .. } = session
            .execute(KernelCommandV2::Preview {
                owner: "rendered-interaction".into(),
                base_revision: 1,
                edit: Box::new(make_box("derived")),
            })
            .unwrap()
            .output
        else {
            panic!("expected a real exact preview");
        };
        (session, lease, EntityIdV2("derived".into()))
    }

    struct ScratchDir(PathBuf);
    impl ScratchDir {
        fn new() -> Self {
            static UNIQUE: AtomicU64 = AtomicU64::new(0);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "tomo-durable-preview-{}-{}",
                    std::process::id(),
                    UNIQUE.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("temporary directory: {e}"),
                }
            }
        }

        fn join(&self, name: impl AsRef<Path>) -> PathBuf {
            self.0.join(name)
        }
    }
    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn durable_preview_disk_failure_keeps_same_lease_until_checkpoint_and_receipt_publish() {
        let (mut session, lease, id) = fixture();
        let scratch = ScratchDir::new();
        let project = scratch.join("project.json");
        let old_archive = session.export_checkpoint_json().unwrap();
        let old_bytes = serde_json::to_vec(&json!({ "checkpoint": old_archive })).unwrap();
        fs::write(&project, &old_bytes).unwrap();
        let draft = session.preview_entity(&lease, &id).unwrap().unwrap() as *const _;

        let result = session
            .commit_preview_with_checkpoint_at(1, &lease, |_, _| -> io::Result<()> {
                File::create(scratch.join("missing-parent/checkpoint.json")).map(|_| ())
            })
            .unwrap();
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::NotFound));
        assert_eq!(session.revision(), 1);
        assert_eq!(session.history_depths(), (1, 0));
        assert_eq!(session.active_preview(), Some(&lease));
        assert!(session.entity(&id).is_none());
        assert_eq!(session.export_checkpoint_json().unwrap(), old_archive);
        assert_eq!(fs::read(&project).unwrap(), old_bytes);

        let replacement = scratch.join("precisely-staged.json");
        let reply = session
            .commit_preview_with_checkpoint_at(1, &lease, |archive, receipt| -> io::Result<()> {
                let mut f = File::create(&replacement)?;
                let bytes =
                    serde_json::to_vec(&json!({ "checkpoint": archive, "receipt": receipt }))
                        .map_err(io::Error::other)?;
                f.write_all(&bytes)?;
                f.sync_all()?;
                drop(f);
                fs::rename(&replacement, &project)
            })
            .unwrap()
            .unwrap();
        assert_eq!((reply.base_revision, reply.revision), (1, 2));
        assert!(std::ptr::eq(session.entity(&id).unwrap(), draft));
        assert!(session.active_preview().is_none());
        assert_eq!(session.history_depths(), (2, 0));

        let stored: Value = serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
        assert_eq!(stored["receipt"], serde_json::to_value(reply).unwrap());
        assert_eq!(
            stored["checkpoint"].as_str(),
            Some(session.export_checkpoint_json().unwrap().as_str())
        );
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "durable/reopened",
            stored["checkpoint"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(cold.revision(), 2);
        assert_eq!(cold.entity(&id), session.entity(&id));
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id).is_none());
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.entity(&id), session.entity(&id));
    }

    #[test]
    fn durable_preview_never_calls_persistence_for_stale_revision_or_lease() {
        let (mut session, lease, _) = fixture();
        let mut foreign = lease.clone();
        foreign.session = "other-session".into();
        let unreachable = |_: &str, _: &_| -> io::Result<()> { panic!("foreign write") };
        assert!(matches!(
            session.commit_preview_with_checkpoint_at(0, &lease, unreachable),
            Err(KernelSessionErrorV2::StaleRevision {
                expected: 0,
                actual: 1
            })
        ));
        assert!(matches!(
            session.commit_preview_with_checkpoint_at(1, &foreign, unreachable),
            Err(KernelSessionErrorV2::StalePreview)
        ));
        assert_eq!(session.active_preview(), Some(&lease));
    }

    #[test]
    fn durable_preview_matches_native_commit_for_mixed_point_body_draft() {
        let (mut durable, lease, _) = fixture();
        durable
            .execute(KernelCommandV2::CancelPreview { lease })
            .unwrap();
        let point = EntityIdV2("point".into());
        durable
            .execute(KernelCommandV2::Point {
                id: point.clone(),
                point: Vec3::new(1., 2., 3.),
            })
            .unwrap();
        let base = durable.export_checkpoint_json().unwrap();
        let mut normal = KernelSessionV2::import_checkpoint_json("durable/normal", &base).unwrap();
        let ids = [
            EntityIdV2("point-copy".into()),
            EntityIdV2("box-copy".into()),
        ];
        let draft = KernelCommandV2::Preview {
            owner: "mixed-array".into(),
            base_revision: 2,
            edit: Box::new(KernelCommandV2::ArrayBatch {
                targets: vec![
                    BatchTargetV2::Entity { id: point },
                    BatchTargetV2::Entity {
                        id: EntityIdV2("source".into()),
                    },
                ],
                pattern: BatchArrayPatternV2::Linear {
                    world_step: Vec3::new(8., 0., 0.),
                    copies: 1,
                },
                outputs: ids
                    .iter()
                    .cloned()
                    .map(|entity_id| BatchDestinationV2::Entity {
                        entity_id,
                        object_id: None,
                    })
                    .collect(),
            }),
        };
        let stage = |session: &mut KernelSessionV2| {
            let KernelOutputV2::Preview { lease, .. } =
                session.execute(draft.clone()).unwrap().output
            else {
                panic!("expected mixed array preview");
            };
            lease
        };
        let lease = stage(&mut durable);
        let normal_lease = stage(&mut normal);
        let shown: Vec<_> = durable
            .preview_entities(&lease, &ids)
            .unwrap()
            .into_iter()
            .map(|row| row as *const _)
            .collect();
        let normal_reply = normal
            .execute(KernelCommandV2::CommitPreview {
                lease: normal_lease,
            })
            .unwrap();
        let normal_archive = normal.export_checkpoint_json().unwrap();
        let reply = durable
            .commit_preview_with_checkpoint_at(2, &lease, |archive, reply| -> io::Result<()> {
                assert_eq!(archive, &normal_archive);
                assert_eq!(
                    serde_json::to_vec(reply).unwrap(),
                    serde_json::to_vec(&normal_reply).unwrap()
                );
                Ok(())
            })
            .unwrap()
            .unwrap();
        assert_eq!((reply.base_revision, reply.revision), (2, 3));
        assert!(durable.active_preview().is_none());
        let mut cold = KernelSessionV2::import_checkpoint_json("durable/mixed-reopen", &normal_archive)
            .unwrap();
        for (id, snapshot) in ids.iter().zip(shown) {
            assert!(std::ptr::eq(durable.entity(id).unwrap(), snapshot));
            assert_eq!(cold.entity(id), durable.entity(id));
        }
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(ids.iter().all(|id| cold.entity(id).is_none()));
    }
}
