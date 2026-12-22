//! Bounded multi-step creation draft. Steps may depend on earlier draft
//! solids, never on an arbitrary existing project ID. Final bodies are
//! certified together through the same native preview and undo journal.
use super::*;
use crate::brep::v2::{FaceId, LoopId};

pub const MAX_DEPENDENT_DRAFT_STEPS: usize = 4;

/// Typed restricted intake for an isolated trusted host or explicit file transaction.
/// Not a live selection or confirmation capability.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DependentDraftStepV1 {
    Box {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        width: f64,
        depth: f64,
        height: f64,
    },
    Cylinder {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    /// Zero-based index of a prior creation step, not a caller-chosen body ID.
    MoveNew {
        source_step: usize,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        world_displacement: Vec3,
    },
    /// A certified planar opening applied to a prior draft-created body.
    /// The trusted planner binds the two faces on that actual draft shape.
    CutPlanarOpeningNew {
        source_step: usize,
        entry_face: FaceId,
        exit_face: FaceId,
        profile: Vec<[f64; 2]>,
        new_outer_rim: LoopId,
    },
}

fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "dependent creation draft",
        reason: reason.into(),
    }
    .into()
}

impl KernelSessionV2 {
    pub fn preview_dependent_draft_at(
        &mut self,
        owner: String,
        base_revision: u64,
        steps: Vec<DependentDraftStepV1>,
    ) -> Result<KernelOutputV2> {
        self.stage_preview(owner, base_revision, |s| {
            s.prepare_dependent_draft(steps).map(Some)
        })
    }

    fn prepare_dependent_draft(&self, steps: Vec<DependentDraftStepV1>) -> Result<EntityEdit> {
        if !(2..=MAX_DEPENDENT_DRAFT_STEPS).contains(&steps.len()) {
            return Err(invalid("expected two to four typed steps"));
        }
        if self.document_graph().is_some() {
            return Err(invalid(
                "authored document graph requires a separately certified draft policy",
            ));
        }
        let mut scratch = KernelSessionV2::new("isolated-dependent-draft")?;
        let mut outputs: Vec<Option<BodyId>> = Vec::with_capacity(steps.len());
        let mut has_dependency = false;
        for step in steps {
            let (command, output) = match step {
                DependentDraftStepV1::Box {
                    id,
                    placement,
                    width,
                    depth,
                    height,
                } => {
                    let command = KernelCommandV2::Box {
                        id: id.clone(),
                        placement,
                        width,
                        depth,
                        height,
                    };
                    (command, Some(id))
                }
                DependentDraftStepV1::Cylinder {
                    id,
                    placement,
                    radius,
                    height,
                } => {
                    let command = KernelCommandV2::Cylinder {
                        id: id.clone(),
                        placement,
                        radius,
                        height,
                    };
                    (command, Some(id))
                }
                DependentDraftStepV1::MoveNew {
                    source_step,
                    world_displacement,
                } => {
                    let body = outputs
                        .get(source_step)
                        .and_then(Option::as_ref)
                        .ok_or_else(|| invalid("source must identify an earlier creation step"))?
                        .clone();
                    has_dependency = true;
                    (
                        KernelCommandV2::Move {
                            body,
                            world_displacement,
                        },
                        None,
                    )
                }
                DependentDraftStepV1::CutPlanarOpeningNew {
                    source_step,
                    entry_face,
                    exit_face,
                    profile,
                    new_outer_rim,
                } => {
                    let body = outputs
                        .get(source_step)
                        .and_then(Option::as_ref)
                        .ok_or_else(|| invalid("source must identify an earlier creation step"))?
                        .clone();
                    if !(3..=16).contains(&profile.len()) {
                        return Err(invalid(
                            "dependent opening profile exceeds certified draft budget",
                        ));
                    }
                    has_dependency = true;
                    (
                        KernelCommandV2::CutPlanarWallOpening {
                            body,
                            entry_face,
                            exit_face,
                            profile,
                            new_outer_rim,
                        },
                        None,
                    )
                }
            };
            let reply = scratch.execute(command)?;
            if reply.base_revision == reply.revision {
                return Err(invalid("unchanged intermediate edit"));
            }
            outputs.push(output);
        }
        if !has_dependency {
            return Err(invalid("at least one dependent step required"));
        }
        let bodies: Vec<BrepBodyV2> = scratch
            .entities()
            .map(|(_, entity)| {
                entity
                    .body()
                    .cloned()
                    .ok_or_else(|| invalid("non-body in typed creation draft"))
            })
            .collect::<Result<Vec<_>>>()?;
        // Every private allocation must be a final published identity. Do
        // not smuggle orphan reservations into a history checkpoint.
        let final_ids: BTreeSet<EntityIdV2> =
            bodies.iter().map(|b| EntityIdV2::from(&b.id)).collect();
        let final_topology: BTreeSet<_> = bodies.iter().flat_map(topology_refs).collect();
        if final_ids != scratch.allocated || final_topology != scratch.allocated_topology {
            return Err(invalid(
                "intermediate allocation is not represented in final bodies",
            ));
        }
        // Validates collisions with *all* original lifetime reserves.
        // Existing entities are not cloned, rewritten, or replaced.
        self.prepare_body_batch(bodies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    fn box_step(id: &str) -> DependentDraftStepV1 {
        DependentDraftStepV1::Box {
            id: BodyId(id.into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 2.,
            depth: 3.,
            height: 4.,
        }
    }
    fn steps() -> Vec<DependentDraftStepV1> {
        vec![
            box_step("A"),
            DependentDraftStepV1::MoveNew {
                source_step: 0,
                world_displacement: Vec3::new(8., 0., 0.),
            },
            DependentDraftStepV1::Box {
                id: BodyId("B".into()),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::new(16., 0., 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                width: 2.,
                depth: 3.,
                height: 4.,
            },
        ]
    }
    fn id(s: &str) -> EntityIdV2 {
        EntityIdV2(s.into())
    }
    #[test]
    fn dependent_creation_publishes_once_and_cold_undo_redo_restores_all() {
        let mut s = KernelSessionV2::new("dependent-proof").unwrap();
        s.execute(KernelCommandV2::Box {
            id: BodyId("protected".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 1.,
            depth: 1.,
            height: 1.,
        })
        .unwrap();
        let before = s.export_checkpoint_json().unwrap();
        let original = s.body(&id("protected")).unwrap().clone();
        let KernelOutputV2::Preview { lease, .. } = s
            .preview_dependent_draft_at("trusted-host".into(), 1, steps())
            .unwrap()
        else {
            panic!("preview required")
        };
        let staged = s.preview_entities(&lease, &[id("A"), id("B")]).unwrap();
        let a = staged[0].body().unwrap().clone();
        let b = staged[1].body().unwrap().clone();
        assert_eq!(a.placement.frame().origin, Vec3::new(8., 0., 0.));
        assert_eq!(b.placement.frame().origin, Vec3::new(16., 0., 0.));
        assert!((measure::measure(&a).unwrap().volume - 24.).abs() < 1e-10);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(s.history_depths(), (1, 0));
        s.execute(KernelCommandV2::CommitPreview {
            lease: lease.clone(),
        })
        .unwrap();
        assert_eq!(s.revision(), 2);
        assert_eq!(s.history_depths(), (2, 0));
        assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
        let committed = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-dependent", &committed).unwrap();
        assert_eq!(cold.body(&id("A")).unwrap(), &a);
        assert_eq!(cold.body(&id("B")).unwrap(), &b);
        assert_eq!(cold.body(&id("protected")).unwrap(), &original);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id("A")).is_none() && cold.entity(&id("B")).is_none());
        assert_eq!(cold.body(&id("protected")).unwrap(), &original);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&id("A")).unwrap(), &a);
        assert_eq!(cold.body(&id("B")).unwrap(), &b);
    }
    #[test]
    fn latest_step_failure_cancel_stale_or_foreign_owner_never_publishes_partly() {
        let mut s = KernelSessionV2::new("dependent-negative").unwrap();
        let before = s.export_checkpoint_json().unwrap();
        let KernelOutputV2::Preview { lease, .. } = s
            .preview_dependent_draft_at("one".into(), 0, steps())
            .unwrap()
        else {
            panic!("preview required")
        };
        let mut bad = steps();
        bad[2] = DependentDraftStepV1::MoveNew {
            source_step: 1,
            world_displacement: Vec3::new(1., 0., 0.),
        };
        assert!(s.preview_dependent_draft_at("one".into(), 0, bad).is_err());
        assert_eq!(s.active_preview(), Some(&lease));
        assert!(s
            .preview_dependent_draft_at("other".into(), 0, steps())
            .is_err());
        assert!(s
            .preview_dependent_draft_at("one".into(), 1, steps())
            .is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        s.execute(KernelCommandV2::CancelPreview {
            lease: lease.clone(),
        })
        .unwrap();
        assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        // Cancellation must not reserve IDs in the formal session.
        assert!(s
            .preview_dependent_draft_at("one".into(), 0, steps())
            .is_ok());
    }
    #[test]
    fn cylinder_dependency_and_retired_id_never_reused() {
        let mut s = KernelSessionV2::new("dependent-cylinder").unwrap();
        let input = || {
            vec![
                DependentDraftStepV1::Cylinder {
                    id: BodyId("cyl".into()),
                    placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                    radius: 2.,
                    height: 3.,
                },
                DependentDraftStepV1::MoveNew {
                    source_step: 0,
                    world_displacement: Vec3::new(4., 0., 0.),
                },
            ]
        };
        let KernelOutputV2::Preview { lease, .. } = s
            .preview_dependent_draft_at("one".into(), 0, input())
            .unwrap()
        else {
            panic!("expected lease")
        };
        let body = s.preview_entities(&lease, &[id("cyl")]).unwrap()[0]
            .body()
            .unwrap();
        assert_eq!(body.placement.frame().origin, Vec3::new(4., 0., 0.));
        assert!((measure::measure(body).unwrap().volume - 12. * std::f64::consts::PI).abs() < 1e-9);
        s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        s.execute(KernelCommandV2::Undo {}).unwrap();
        let previous = s.export_checkpoint_json().unwrap();
        assert!(s
            .preview_dependent_draft_at("one".into(), 2, input())
            .is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), previous);
    }
    #[test]
    fn real_wall_and_opening_plus_slab_share_one_preview_and_cold_undo() {
        let id = BodyId("draft-wall".into());
        let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
        let stock = primitives::create_box(id.clone(), placement, 8., 0.25, 3.5).unwrap();
        let front = stock
            .faces
            .iter()
            .find(|f| edit::normal(f, "draft-probe").unwrap() == -Vec3::unit_y())
            .unwrap();
        let back = stock
            .faces
            .iter()
            .find(|f| edit::normal(f, "draft-probe").unwrap() == Vec3::unit_y())
            .unwrap();
        let chart = edit::frame(front, "draft-probe").unwrap();
        let profile = [[1.25, 0.875], [2.75, 0.875], [2.75, 2.375], [1.25, 2.375]]
            .map(|[x, z]| {
                let relative = Vec3::new(x, chart.origin.y, z) - chart.origin;
                [relative.dot(chart.x_axis), relative.dot(chart.y_axis)]
            })
            .to_vec();
        let mut s = KernelSessionV2::new("draft-wall-host").unwrap();
        let before = s.export_checkpoint_json().unwrap();
        let steps = vec![
            DependentDraftStepV1::Box {
                id: id.clone(),
                placement,
                width: 8.,
                depth: 0.25,
                height: 3.5,
            },
            DependentDraftStepV1::CutPlanarOpeningNew {
                source_step: 0,
                entry_face: front.id.clone(),
                exit_face: back.id.clone(),
                profile,
                new_outer_rim: LoopId("draft-window".into()),
            },
            DependentDraftStepV1::Box {
                id: BodyId("slab".into()),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::new(0., 0., 4.),
                    ..Plane::xy()
                })
                .unwrap(),
                width: 8.,
                depth: 4.,
                height: 0.25,
            },
        ];
        let KernelOutputV2::Preview { lease, .. } = s
            .preview_dependent_draft_at("one".into(), 0, steps)
            .unwrap()
        else {
            panic!("expected lease")
        };
        let ids = [EntityIdV2::from(&id), EntityIdV2("slab".into())];
        let visible = s.preview_entities(&lease, &ids).unwrap();
        let wall = visible[0].body().unwrap().clone();
        let slab = visible[1].body().unwrap().clone();
        assert_eq!(
            (wall.vertices.len(), wall.edges.len(), wall.faces.len()),
            (16, 24, 10)
        );
        assert!((measure::measure(&wall).unwrap().volume - 6.4375).abs() < 1e-10);
        assert!((measure::measure(&slab).unwrap().volume - 8.).abs() < 1e-10);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        s.execute(KernelCommandV2::CommitPreview {
            lease: lease.clone(),
        })
        .unwrap();
        assert_eq!(s.history_depths(), (1, 0));
        let raw = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("new-wall-incarnation", &raw).unwrap();
        assert!(cold
            .execute(KernelCommandV2::CommitPreview { lease })
            .is_err());
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&ids[0]).unwrap(), &wall);
        assert_eq!(cold.body(&ids[1]).unwrap(), &slab);
    }
}
