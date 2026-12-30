use super::*;
use crate::profession_container::Profession;

fn geometry(id: &str, volume: f64) -> LineageGeometry {
    LineageGeometry {
        entity_id: id.into(),
        body_id: Some(format!("body-{id}")),
        object_id: Some(format!("object-{id}")),
        area_m2: Some(volume * 2.),
        volume_m3: Some(volume),
        ifc_assignment: None,
    }
}
fn split() -> LineageEdge {
    LineageEdge {
        revision: 4,
        component: 0,
        undo_depth: 2,
        kind: LineageKind::Split,
        sources: vec![geometry("original", 12.)],
        targets: vec![geometry("left", 3.), geometry("right", 9.)],
        face_links: vec![],
    }
}
fn anchor() -> ProfessionAnchor {
    ProfessionAnchor {
        id: "meeting-room".into(),
        source_profession: Profession::Construction,
        source_project_id: "construction".into(),
        source_native_id: None,
        target_profession: Profession::Architecture,
        target_project_id: "architecture".into(),
        target_native_id: "object-original".into(),
    }
}
fn decision(resolution: LineageResolution) -> LineageDecision {
    LineageDecision {
        revision: 4,
        component: 0,
        actor: "Architect".into(),
        reason: "Confirmed office allocations".into(),
        resolution,
    }
}

#[test]
fn split_preserves_unresolved_anchor_then_resolves_and_replays_history() {
    let a = [anchor()];
    let mut ledger = LineageLedger::default();
    ledger.record_edit(1, Some(split())).unwrap();
    let report = ledger.report(2, None, &a, "architecture").unwrap();
    assert_eq!(report.ambiguities.len(), 1);
    assert_eq!(
        report.ambiguities[0].candidates[0].volume_fraction,
        Some(0.25)
    );
    assert_eq!(
        report.ambiguities[0].candidates[1].area_fraction,
        Some(0.75)
    );
    assert_eq!(report.ambiguities[0].affected_references.len(), 1);
    ledger
        .resolve(
            2,
            decision(LineageResolution::SplitProportionally {
                basis: LineageBasis::Volume,
            }),
        )
        .unwrap();
    let report = ledger.report(2, None, &a, "architecture").unwrap();
    assert!(report.ambiguities.is_empty());
    assert_eq!(report.references[0].targets[0].native_id, "object-left");
    assert_eq!(report.references[0].targets[0].share, Some(0.25));
    assert_eq!(report.references[0].targets[1].native_id, "object-right");
    assert_eq!(report.references[0].targets[1].share, Some(0.75));
    let undo = ledger.report(1, None, &a, "architecture").unwrap();
    assert_eq!(undo.references[0].targets[0].native_id, "object-original");
    assert_eq!(ledger.report(2, None, &a, "architecture").unwrap(), report);
    ledger.record_edit(1, None).unwrap();
    assert_eq!(ledger.edges().len(), 1);
    assert_eq!(ledger.report(2, None, &a, "architecture").unwrap(), undo);
}

#[test]
fn replacement_auto_continues_and_merge_requires_explicit_confirmation() {
    let a = [anchor()];
    let mut ledger = LineageLedger::default();
    let mut edge = split();
    edge.kind = LineageKind::Replace;
    edge.targets = vec![geometry("replacement", 12.)];
    ledger.record_edit(1, Some(edge)).unwrap();
    let mut edge = split();
    edge.kind = LineageKind::Merge;
    edge.revision = 5;
    edge.undo_depth = 3;
    edge.sources = vec![geometry("replacement", 12.), geometry("office", 2.)];
    edge.targets = vec![geometry("combined", 14.)];
    ledger.record_edit(2, Some(edge)).unwrap();
    assert_eq!(
        ledger
            .report(2, None, &a, "architecture")
            .unwrap()
            .references[0]
            .targets[0]
            .native_id,
        "object-replacement"
    );
    assert_eq!(
        ledger
            .report(3, None, &a, "architecture")
            .unwrap()
            .ambiguities[0]
            .revision,
        5
    );
    let mut d = decision(LineageResolution::ConfirmMerge);
    d.revision = 5;
    ledger.resolve(3, d).unwrap();
    assert_eq!(
        ledger
            .report(3, None, &a, "architecture")
            .unwrap()
            .references[0]
            .targets[0]
            .native_id,
        "object-combined"
    );
}

#[test]
fn unresolved_reference_is_reported_at_downstream_ambiguous_edits() {
    let a = [anchor()];
    let mut ledger = LineageLedger::default();
    ledger.record_edit(1, Some(split())).unwrap();
    let mut continuation = split();
    continuation.revision = 5;
    continuation.undo_depth = 3;
    continuation.sources = vec![geometry("right", 9.)];
    continuation.targets = vec![geometry("rear", 5.), geometry("front", 4.)];
    ledger.record_edit(2, Some(continuation)).unwrap();
    let pending = ledger.report(3, None, &a, "architecture").unwrap();
    assert_eq!(pending.references[0].unresolved_revisions, vec![4, 5]);
    assert!(pending.references[0].targets.is_empty());
    assert_eq!(pending.ambiguities.len(), 2);
    ledger
        .resolve(
            3,
            decision(LineageResolution::Assign {
                target_id: "left".into(),
            }),
        )
        .unwrap();
    let resolved = ledger.report(3, None, &a, "architecture").unwrap();
    assert!(resolved.ambiguities.is_empty());
    assert_eq!(resolved.references[0].targets[0].native_id, "object-left");
    assert_eq!(resolved.active_revisions, vec![4, 5]);
}

#[test]
fn actual_split_recomputes_program_volume_and_survives_two_native_cold_opens() {
    use crate::program_brief::{ProgramMetric, ProgramRequirement, ProgramTarget};
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelLocalPlaneV2},
        measure::measure,
        BodyId, FaceId, RigidPlacement,
    };
    let mut session = KernelSessionV2::new("program-lineage-native").unwrap();
    session
        .execute(KernelCommandV2::Box {
            id: BodyId("room".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 4.,
            depth: 3.,
            height: 2.,
        })
        .unwrap();
    let body = |s: &KernelSessionV2, id: &str| {
        let m = measure(s.body(&EntityIdV2(id.into())).unwrap()).unwrap();
        LineageGeometry {
            entity_id: id.into(),
            body_id: Some(id.into()),
            object_id: None,
            area_m2: Some(m.area),
            volume_m3: Some(m.volume),
            ifc_assignment: None,
        }
    };
    let source = body(&session, "room");
    session
        .execute(KernelCommandV2::SplitPlane {
            body: BodyId("room".into()),
            local_plane: KernelLocalPlaneV2 {
                origin: Vec3::new(1., 0., 0.),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x(),
            },
            negative_body: BodyId("west".into()),
            positive_body: BodyId("east".into()),
            section_face: FaceId("section".into()),
        })
        .unwrap();
    let mut ledger = LineageLedger::default();
    ledger
        .record_edit(
            1,
            Some(LineageEdge {
                revision: session.revision(),
                component: 0,
                undo_depth: session.history_depths().0,
                kind: LineageKind::Split,
                sources: vec![source],
                targets: vec![body(&session, "west"), body(&session, "east")],
                face_links: vec![],
            }),
        )
        .unwrap();
    let brief = ProgramBrief {
        schema: "tomo.program-brief/1".into(),
        id: "project-program".into(),
        title: "Project program".into(),
        requirements: vec![ProgramRequirement {
            id: "office-volume".into(),
            label: "Office volume".into(),
            metric: ProgramMetric::VolumeM3,
            target: ProgramTarget {
                min: Some(24.),
                max: Some(24.),
                tolerance: 1e-9,
            },
            bindings: vec![ProgramBinding {
                native: Some(ProgramNativeSelector {
                    kind: ProgramNativeKind::Body,
                    id: "room".into(),
                    body_id: None,
                }),
                ifc: None,
            }],
            denominator_bindings: vec![],
        }],
        space_registry: vec![],
    };
    session = KernelSessionV2::import_checkpoint_json(
        "first-cold",
        &session.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    let pending = evaluate_program_brief_with_lineage(&session, &brief, &[], &ledger).unwrap();
    assert_eq!(pending.rows[0].status, ProgramStatus::Unverified);
    assert!(pending.rows[0].issues[0].contains("AmbiguousReference"));
    assert!(pending.rows[0].measured.is_none());
    ledger
        .resolve(
            session.history_depths().0,
            LineageDecision {
                revision: session.revision(),
                component: 0,
                actor: "Architect".into(),
                reason: "Both parts remain within the office allocation".into(),
                resolution: LineageResolution::SplitProportionally {
                    basis: LineageBasis::Volume,
                },
            },
        )
        .unwrap();
    session = KernelSessionV2::import_checkpoint_json(
        "second-cold",
        &session.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    let evaluate =
        |s: &KernelSessionV2| evaluate_program_brief_with_lineage(s, &brief, &[], &ledger).unwrap();
    let allocated = evaluate(&session);
    assert_eq!(allocated.rows[0].status, ProgramStatus::Pass);
    assert_eq!(allocated.rows[0].measured.unwrap().lower, 24.);
    assert_eq!(allocated.rows[0].root_ids.len(), 2);
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(evaluate(&session).rows[0].root_ids, ["room"]);
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        evaluate(&session).rows[0].root_ids,
        allocated.rows[0].root_ids
    );
}

#[test]
fn separate_lineage_components_in_one_undo_edit_have_independent_decisions() {
    let mut a = anchor();
    a.id = "one".into();
    let mut b = a.clone();
    b.id = "two".into();
    b.target_native_id = "object-second".into();
    let edge = split();
    let mut second = split();
    second.component = 1;
    second.sources = vec![geometry("second", 8.)];
    second.targets = vec![geometry("room-1", 4.), geometry("room-2", 4.)];
    let mut ledger = LineageLedger::default();
    ledger.record_batch(1, vec![edge, second]).unwrap();
    let anchors = [a, b];
    assert_eq!(
        ledger
            .report(2, None, &anchors, "architecture")
            .unwrap()
            .ambiguities
            .len(),
        2
    );
    ledger
        .resolve(
            2,
            decision(LineageResolution::Assign {
                target_id: "left".into(),
            }),
        )
        .unwrap();
    let pending = ledger.report(2, None, &anchors, "architecture").unwrap();
    assert_eq!(pending.ambiguities.len(), 1);
    assert_eq!(pending.ambiguities[0].component, 1);
    let mut d = decision(LineageResolution::Assign {
        target_id: "room-2".into(),
    });
    d.component = 1;
    ledger.resolve(2, d).unwrap();
    let current = ledger.report(2, None, &anchors, "architecture").unwrap();
    assert_eq!(current.references[0].targets[0].native_id, "object-left");
    assert_eq!(current.references[1].targets[0].native_id, "object-room-2");
    assert!(ledger
        .report(1, None, &anchors, "architecture")
        .unwrap()
        .active_edges
        .is_empty());
}

#[test]
fn face_tracks_only_witnessed_faces_and_gaps_leave_redo_when_branched() {
    let mut edge = split();
    edge.face_links = vec![LineageFaceLink {
        source_body_id: "body-original".into(),
        source_face_id: "original-floor".into(),
        target_body_id: "body-right".into(),
        target_face_id: "right-floor".into(),
    }];
    let mut ledger = LineageLedger::default();
    ledger.record_edit(1, Some(edge)).unwrap();
    ledger
        .record_gap(
            1,
            LineageGap {
                revision: 4,
                undo_depth: 2,
                diagnostic: "Disconnected surface ancestry unavailable".into(),
                touched_ids: vec!["curve-extra".into()],
            },
        )
        .unwrap();
    let face = |id: &str| ProgramNativeSelector {
        kind: ProgramNativeKind::Face,
        id: id.into(),
        body_id: Some("body-original".into()),
    };
    let replay = Replay::new(&ledger, 2).unwrap();
    let (next, pending) = replay.apply(
        &face("original-floor"),
        false,
        BindingBirth::default(),
        false,
    );
    assert!(pending.is_empty());
    assert_eq!(next[0].selector.id, "right-floor");
    assert_eq!(next[0].selector.body_id.as_deref(), Some("body-right"));
    let (next, pending) =
        replay.apply(&face("removed-side"), false, BindingBirth::default(), false);
    assert_eq!(
        pending,
        vec![LineageEventId {
            revision: 4,
            component: 0
        }]
    );
    assert!(next.is_empty());
    assert_eq!(
        ledger
            .report(2, None, &[], "architecture")
            .unwrap()
            .gaps
            .len(),
        1
    );
    ledger.record_edit(1, None).unwrap();
    assert!(ledger
        .report(2, None, &[], "architecture")
        .unwrap()
        .gaps
        .is_empty());
}

#[test]
fn incompatible_native_ifc_assignments_require_named_merge_source() {
    use tomo_nurbs::brep::v2::session_document::DocumentIdV2;
    let mut a = geometry("old-wall", 4.);
    let mut b = geometry("old-beam", 3.);
    for (geometry, class) in [(&mut a, "IfcWall"), (&mut b, "IfcBeam")] {
        geometry.ifc_assignment = Some(IfcAssignment {
            id: DocumentIdV2(geometry.object_id.clone().unwrap()),
            class: Some(class.into()),
            predefined: None,
            storey: None,
        });
    }
    let mut edge = split();
    edge.kind = LineageKind::Merge;
    edge.sources = vec![a, b];
    edge.targets = vec![geometry("replacement-root", 7.)];
    let mut ledger = LineageLedger::default();
    ledger.record_edit(1, Some(edge)).unwrap();
    let pending = ledger.report(2, None, &[], "architecture").unwrap();
    assert_eq!(pending.ambiguities[0].affected_references.len(), 2);
    assert!(ledger
        .resolve(2, decision(LineageResolution::ConfirmMerge))
        .is_err());
    ledger
        .resolve(
            2,
            decision(LineageResolution::ConfirmMergeWithAssignment {
                source_id: "old-wall".into(),
            }),
        )
        .unwrap();
    let confirmed = ledger.report(2, None, &[], "architecture").unwrap();
    assert!(confirmed.ambiguities.is_empty());
    assert_eq!(
        confirmed.references[0].targets[0].native_id,
        "object-replacement-root"
    );
    assert!(confirmed.references[1].superseded);
    assert!(confirmed.references[1].targets.is_empty());
}

#[test]
fn binding_authored_on_undo_sees_reactivated_split_and_other_bindings_keep_birth() {
    use crate::program_brief::{ProgramMetric, ProgramRequirement, ProgramTarget};
    let row = |id: &str| ProgramRequirement {
        id: id.into(),
        label: id.into(),
        metric: ProgramMetric::VolumeM3,
        target: ProgramTarget {
            min: Some(1.),
            max: None,
            tolerance: 0.,
        },
        bindings: vec![ProgramBinding {
            native: Some(ProgramNativeSelector {
                kind: ProgramNativeKind::Entity,
                id: "original".into(),
                body_id: None,
            }),
            ifc: None,
        }],
        denominator_bindings: vec![],
    };
    let prior = ProgramBrief {
        schema: "tomo.program-brief/1".into(),
        id: "brief".into(),
        title: "Program".into(),
        requirements: vec![row("old")],
        space_registry: vec![],
    };
    let mut edge = split();
    edge.targets[0] = geometry("original", 3.);
    let mut ledger = LineageLedger::default();
    ledger.record_edit(1, Some(edge)).unwrap();
    let mut at_split = prior.clone();
    at_split.title = "Renamed program".into();
    at_split.requirements.push(row("new-at-depth-two"));
    ledger
        .record_program_bindings(Some(&prior), &at_split, 4, 2)
        .unwrap();
    let report = ledger
        .report(2, Some(&at_split), &[], "architecture")
        .unwrap();
    assert_eq!(report.references[0].unresolved_revisions, vec![4]);
    assert_eq!(report.references[1].targets[0].native_id, "original");
    let mut at_undo = at_split.clone();
    at_undo.requirements.push(row("new-after-undo"));
    ledger
        .record_program_bindings(Some(&at_split), &at_undo, 5, 1)
        .unwrap();
    let restored = ledger
        .report(2, Some(&at_undo), &[], "architecture")
        .unwrap();
    assert_eq!(restored.references[0].unresolved_revisions, vec![4]);
    assert_eq!(restored.references[1].targets[0].native_id, "original");
    assert_eq!(restored.references[2].unresolved_revisions, vec![4]);
}
