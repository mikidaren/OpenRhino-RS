use super::*;
use crate::brep::v2::{
    command::{FaceTargetV2, KernelCommandV2 as Cmd},
    session_document::*,
    *,
};
use tomo_geom::Plane;
fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn bid(s: &str) -> BodyId {
    BodyId(s.into())
}
fn fid(s: &str) -> FaceId {
    FaceId(s.into())
}
fn stock(s: &str) -> BrepBodyV2 {
    primitives::create_box(
        bid(s),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        6.,
        4.,
    )
    .unwrap()
}
fn put(s: &mut KernelSessionV2, bs: Vec<BrepBodyV2>) {
    s.import_entities_atomic_at(
        s.revision(),
        bs.into_iter()
            .map(|body| KernelEntityV2::Body { body })
            .collect(),
    )
    .unwrap();
}
fn part(s: &mut KernelSessionV2, b: &str, min: [f64; 2], max: [f64; 2]) {
    s.execute(Cmd::PartitionFaceRect {
        target: FaceTargetV2 {
            body: bid(b),
            face: fid("f1"),
        },
        min_uv: min,
        max_uv: max,
        new_face: fid("removable"),
    })
    .unwrap();
}
fn merge(ids: &[&str]) -> Cmd {
    Cmd::MergeAllCoplanarFaces {
        targets: ids.iter().map(|s| id(s)).collect(),
    }
}
#[test]
fn merge_coplanar_two_solids_in_one_journal_one_cold_undo_and_a_true_noop() {
    let mut s = KernelSessionV2::new("two").unwrap();
    let orig = [stock("a"), stock("b"), stock("already-clean")];
    put(&mut s, orig.to_vec());
    for x in ["a", "b"] {
        part(&mut s, x, [1., 1.], [3., 4.])
    }
    let before = ["a", "b"].map(|x| s.body(&id(x)).unwrap().clone());
    let h = s.history_depths();
    let r = s.execute(merge(&["a", "already-clean", "b"])).unwrap();
    let KernelOutputV2::Edited { change } = r.output else {
        panic!()
    };
    assert_eq!(change.upserted, vec![id("a"), id("b")]);
    assert!(change.removed.is_empty());
    assert_eq!(change.topology.merged.len(), 2);
    assert!(change
        .topology
        .merged
        .iter()
        .all(|m| m.from.len() == 2 && m.into.entity == TopologyId::Face(fid("f1"))));
    assert_eq!(s.history_depths(), (h.0 + 1, 0));
    for b in &orig {
        assert_eq!(s.body(&id(&b.id.0)).unwrap(), b);
        validate::validate(b, 1e-9).unwrap();
        assert_eq!(measure::measure(b).unwrap().volume, 192.);
    }
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
    assert!(matches!(
        cold.execute(merge(&["a", "b"])).unwrap().output,
        KernelOutputV2::Unchanged
    ));
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    cold.execute(Cmd::Undo {}).unwrap();
    for b in &before {
        assert_eq!(cold.body(&id(&b.id.0)).unwrap(), b);
    }
    cold.execute(Cmd::Redo {}).unwrap();
    for b in &orig {
        assert_eq!(cold.body(&id(&b.id.0)).unwrap(), b);
    }
}
#[test]
fn merge_coplanar_keeps_actual_through_hole_and_its_jambs() {
    let mut s = KernelSessionV2::new("portal").unwrap();
    put(&mut s, vec![stock("wall")]);
    s.execute(Cmd::CutPlanarWallOpening {
        body: bid("wall"),
        entry_face: fid("f1"),
        exit_face: fid("f0"),
        profile: vec![[2., 2.], [6., 2.], [6., 4.], [2., 4.]],
        new_outer_rim: LoopId("window".into()),
    })
    .unwrap();
    let portal = s.body(&id("wall")).unwrap().clone();
    let m = measure::measure(&portal).unwrap();
    assert_eq!(m.volume, 160.);
    assert!(portal
        .faces
        .iter()
        .any(|f| f.inner_loops.contains(&LoopId("window".into()))));
    part(&mut s, "wall", [0.5, 0.5], [1.5, 1.5]);
    s.execute(merge(&["wall"])).unwrap();
    let after = s.body(&id("wall")).unwrap();
    assert_eq!(after, &portal);
    assert_eq!(measure::measure(after).unwrap(), m);
    validate::validate(after, 1e-9).unwrap();
}
fn uid(n: u8) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
}
#[test]
fn merge_coplanar_invalid_last_target_and_hidden_locked_graph_leave_prior_partition_intact() {
    let mut s = KernelSessionV2::new("guard").unwrap();
    put(&mut s, vec![stock("first"), stock("locked")]);
    for x in ["first", "locked"] {
        part(&mut s, x, [1., 1.], [3., 4.]);
    }
    s.execute(Cmd::Point {
        id: id("point"),
        point: Vec3::zero(),
    })
    .unwrap();
    s.execute(Cmd::Line {
        id: id("line"),
        start: Vec3::zero(),
        end: Vec3::unit_x(),
    })
    .unwrap();
    s.execute(Cmd::DocumentEdit {
        edit: DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(1),
            name: "墙".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }),
    })
    .unwrap();
    s.execute(Cmd::DocumentEdit {
        edit: DocumentEditV2::Attach(vec![DocumentObjectV2 {
            id: uid(2),
            name: "Locked".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Locked,
            layer: uid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id("locked") },
        }]),
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    for ids in [
        vec!["first", "point"],
        vec!["first", "line"],
        vec!["first", "missing"],
        vec!["first", "locked"],
        vec!["first", "first"],
        vec![],
    ] {
        assert!(s.execute(merge(&ids)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}
fn top_sheet(name: &str, x: f64) -> BrepBodyV2 {
    let mut b = stock(name);
    let mut f = b.faces.iter().find(|f| f.id == fid("f1")).unwrap().clone();
    let shift = Vec3::unit_x() * x;
    let Surface3D::Plane { frame } = &mut f.surface else {
        panic!()
    };
    frame.origin = frame.origin + shift;
    b.shells[0].kind = ShellKind::Open;
    b.shells[0].faces = vec![f.id.clone()];
    b.loops.retain(|l| Some(&l.id) == f.outer_loop.as_ref());
    b.faces = vec![f];
    b.coedges.retain(|c| b.loops[0].coedges.contains(&c.id));
    for c in &mut b.coedges {
        c.twin = None;
    }
    b.edges.retain(|e| b.coedges.iter().any(|c| c.edge == e.id));
    for e in &mut b.edges {
        let Curve3D::Line { start, end } = &mut e.curve else {
            panic!()
        };
        *start = *start + shift;
        *end = *end + shift;
    }
    b.vertices
        .retain(|v| b.edges.iter().any(|e| e.start == v.id || e.end == v.id));
    for v in &mut b.vertices {
        v.position = v.position + shift;
    }
    validate::validate(&b, 1e-9).unwrap();
    b
}
#[test]
fn merge_coplanar_adjacent_three_sheet_charts_remove_only_two_real_seams() {
    let mut s = KernelSessionV2::new("sheets").unwrap();
    put(
        &mut s,
        vec![
            top_sheet("a", 0.),
            top_sheet("b", 8.),
            top_sheet("c", 16.),
            stock("wall"),
        ],
    );
    // Even coincident entire edges in different selected bodies must not
    // manufacture an incidence: Merge simplifies existing topology, not Join.
    assert!(matches!(
        s.execute(merge(&["a", "b", "c"])).unwrap().output,
        KernelOutputV2::Unchanged
    ));
    let p = crate::brep::v2::command::KernelLocalPlaneV2 {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    };
    s.execute(Cmd::ReplaceExact {
        edit: ExactReplacementV2::Join {
            sources: vec![id("c"), id("a"), id("b")],
            result: id("roof"),
            chart: p,
            closed: false,
            object_ids: vec![],
        },
    })
    .unwrap();
    let before = s.body(&id("roof")).unwrap().clone();
    assert_eq!(before.faces.len(), 3);
    let seam = before
        .coedges
        .iter()
        .filter(|c| c.twin.is_some())
        .map(|c| c.edge.clone())
        .collect::<BTreeSet<_>>();
    assert_eq!(seam.len(), 2);
    // Perturb an existing shared use below the input fit tolerance. Its
    // world-space twin still shares the edge; the two trimmed face regions no
    // longer agree exactly and cannot be simplified by a healing tolerance.
    let mut perturbed = before.clone();
    let c = perturbed
        .coedges
        .iter_mut()
        .find(|c| c.twin.is_some())
        .unwrap();
    let PCurve2D::Line { start, .. } = &mut c.pcurve else {
        panic!()
    };
    start[0] += 1e-12;
    validate::validate(&perturbed, 1e-9).unwrap();
    assert!(topology::merge(&perturbed, 1e-9).is_err());
    part(&mut s, "wall", [1., 1.], [3., 4.]);
    let wall = s.body(&id("wall")).unwrap().clone();
    let r = s.execute(merge(&["roof", "wall"])).unwrap();
    let KernelOutputV2::Edited { change } = r.output else {
        panic!()
    };
    assert_eq!(change.upserted, vec![id("roof"), id("wall")]);
    assert_eq!(s.body(&id("wall")).unwrap(), &stock("wall"));
    let b = s.body(&id("roof")).unwrap();
    validate::validate(b, 1e-9).unwrap();
    assert_eq!(
        (
            b.faces.len(),
            b.loops.len(),
            b.edges.len(),
            b.vertices.len()
        ),
        (1, 1, 8, 8)
    );
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    assert!(b.coedges.iter().all(|u| u.twin.is_none()));
    assert!(b
        .edges
        .iter()
        .all(|e| !seam.contains(&e.id) && before.edges.contains(e)));
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.body(&id("roof")).unwrap(), &before);
    assert_eq!(s.body(&id("wall")).unwrap(), &wall);
}

#[test]
fn remove_selected_faces_is_one_native_edit_with_undo_redo() {
    let mut s=KernelSessionV2::new("delete-faces").unwrap();
    let a=stock("a");let b=stock("b");let untouched=stock("untouched");
    put(&mut s,vec![a.clone(),b.clone(),untouched.clone()]);
    let targets=vec![FaceTargetV2{body:a.id.clone(),face:a.faces[0].id.clone()},
        FaceTargetV2{body:b.id.clone(),face:b.faces[0].id.clone()}];
    let history=s.history_depths();
    let result=s.execute(Cmd::RemoveFaces{targets}).unwrap();
    let KernelOutputV2::Edited{change}=result.output else {panic!("native edit not published")};
    assert_eq!(change.upserted,vec![id("a"),id("b")]);
    assert!(change.removed.is_empty());
    let changed_a=s.body(&id("a")).unwrap().clone();
    assert_eq!(changed_a.faces.len(),a.faces.len()-1);
    assert_eq!(changed_a.shells[0].kind,ShellKind::Open);
    assert_eq!(changed_a.placement,a.placement);
    assert!(changed_a.faces.iter().all(|f|a.faces.contains(f)));
    assert_eq!(s.body(&id("untouched")).unwrap(),&untouched);
    assert_eq!(s.history_depths().0,history.0+1);
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.body(&id("a")).unwrap(),&a);
    assert_eq!(s.body(&id("b")).unwrap(),&b);
    s.execute(Cmd::Redo {}).unwrap();
    assert_eq!(s.body(&id("a")).unwrap(),&changed_a);
    assert_eq!(s.body(&id("untouched")).unwrap(),&untouched);
}
#[test]
fn remove_mixed_full_sheet_and_solid_face_in_one_replayable_edit() {
    let mut s = KernelSessionV2::new("mixed-face-delete").unwrap();
    let solid = stock("solid");
    let sheet = top_sheet("sheet", 12.);
    let other = stock("other");
    put(&mut s, vec![solid.clone(), sheet.clone(), other.clone()]);
    let layer = DocumentLayerV2 {
        id: uid(1), name: "Assembly".into(), parent: None, material: None,
        color: [0; 4], plot_color: [0; 4], plot_weight_mm: 0.,
        visible: true, locked: false, expanded: true,
    };
    s.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Initialize(layer.clone()) }).unwrap();
    let objects = [("solid", 2), ("sheet", 3), ("other", 4)].map(|(name, index)| {
        DocumentObjectV2 {
            id: uid(index), name: name.into(), owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal, layer: layer.id.clone(), material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id(name) },
        }
    });
    s.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Attach(objects.to_vec()) }).unwrap();
    s.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Group(GroupEditV2::Group {
        id: uid(5), name: "Keep assembly".into(), members: vec![uid(2), uid(3), uid(4)],
    }) }).unwrap();
    let paint = mixed_face_test_material();
    s.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Paint(PaintV2 {
        initialize: None, attach: Vec::new(), material: Some(paint),
        targets: vec![
            PaintTargetV2::Face { id: uid(2), face: "f0".into() },
            PaintTargetV2::Face { id: uid(2), face: "f1".into() },
            PaintTargetV2::Face { id: uid(3), face: sheet.faces[0].id.0.clone() },
            PaintTargetV2::Face { id: uid(4), face: "f1".into() },
        ],
    }) }).unwrap();
    let graph = s.document_graph().unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let targets = vec![
        FaceTargetV2 { body: solid.id.clone(), face: fid("f1") },
        FaceTargetV2 { body: sheet.id.clone(), face: fid("missing") },
    ];
    assert!(s.execute(Cmd::RemoveFaces { targets }).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let targets = vec![
        FaceTargetV2 { body: sheet.id.clone(), face: sheet.faces[0].id.clone() },
        FaceTargetV2 { body: solid.id.clone(), face: fid("f1") },
    ];
    let (revision, history) = (s.revision(), s.history_depths());
    let result = s.execute(Cmd::RemoveFaces { targets }).unwrap();
    let KernelOutputV2::Edited { change } = result.output else { panic!("mixed edit not published"); };
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(s.history_depths(), (history.0 + 1, 0));
    assert_eq!(change.upserted, vec![id("solid")]);
    assert_eq!(change.removed, vec![id("sheet")]);
    assert!(change.document_changed);
    assert_eq!(change.document_removed, vec![uid(3)]);
    assert!(change.topology.deleted.iter().any(|item| item.body == sheet.id));
    assert!(change.topology.deleted.iter().any(|item| item.body == solid.id));
    let retained = s.body(&id("solid")).unwrap().clone();
    assert_eq!(retained.shells[0].kind, ShellKind::Open);
    assert_eq!(retained.faces.len(), solid.faces.len() - 1);
    assert!(retained.faces.iter().all(|f| solid.faces.contains(f)));
    assert_eq!(s.body(&id("other")).unwrap(), &other);
    let updated = s.document_graph().unwrap().clone();
    assert_eq!(updated.layers, graph.layers);
    assert_eq!(updated.objects, vec![objects[0].clone(), objects[2].clone()]);
    assert_eq!(updated.groups[0].id, uid(5));
    assert_eq!(updated.groups[0].members, vec![uid(2), uid(4)]);
    let mut surviving_paint = graph.materials[0].clone();
    surviving_paint.face_bindings = vec![(uid(2), "f0".into()), (uid(4), "f1".into())];
    assert_eq!(updated.materials, vec![surviving_paint]);

    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-mixed-removal", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    let undo = cold.execute(Cmd::Undo {}).unwrap();
    let KernelOutputV2::Edited { change } = undo.output else { panic!("undo did not publish"); };
    assert_eq!(change.document_upserted, vec![uid(3)]);
    assert_eq!(cold.document_graph(), Some(&graph));
    assert_eq!(cold.body(&id("solid")).unwrap(), &solid);
    assert_eq!(cold.body(&id("sheet")).unwrap(), &sheet);
    let undone = cold.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-undone-removal", &undone).unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&updated));
    assert_eq!(cold.body(&id("solid")).unwrap(), &retained);
    assert!(cold.entity(&id("sheet")).is_none());
    assert_eq!(cold.body(&id("other")).unwrap(), &other);
    let archive: serde_json::Value = serde_json::from_str(&checkpoint).unwrap();
    for variant in 0..4 {
        let mut edited = archive.clone();
        if variant == 0 {
            // Drop both the witness and its index: ordinary graph history
            // must still not authorize this mixed geometry/graph transition.
            edited.as_object_mut().unwrap().remove("witnessed");
        }
        let tail = edited["edits"].as_array_mut().unwrap().last_mut().unwrap();
        match variant {
            0 => { tail.as_object_mut().unwrap().remove("mixed_witness"); },
            1 => tail["mixed_witness"]["operation"]["targets"][1]["face"] = serde_json::json!("f0"),
            2 => tail["document"]["groups"][0]["name"] = serde_json::json!("Wrong group"),
            _ => { tail["evolution"]["deleted"].as_array_mut().unwrap().pop(); },
        }
        assert!(KernelSessionV2::import_checkpoint_json("reject", &edited.to_string()).is_err(), "variant {variant}");
    }
}

fn mixed_face_test_material() -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings: Vec::new(), id: uid(6), name: "Face finish".into(), plugin_id: None,
        ambient: [0; 4], diffuse: [22, 80, 28, 0], emission: [0; 4], specular: [0; 4],
        reflection: [0; 4], transparent: [0; 4], ior: 1.5, reflectivity: 0.,
        shine: 0., transparency: 0., shareable: true, disable_lighting: false,
        fresnel: false, reflection_glossiness: 0., refraction_glossiness: 0.,
        fresnel_ior: 1.5, render_material_id: None, use_texture_alpha: false,
    }
}


#[test]
fn mixed_face_removal_keeps_optional_graph_and_ignores_target_order() {
    let targets = ["left", "sheet", "right"].map(|name| FaceTargetV2 {
        body: bid(name), face: fid("f1"),
    });
    for linked in [None, Some(("left", false)), Some(("left", true)), Some(("sheet", false))] {
        let mut base = KernelSessionV2::new("mixed-bindings").unwrap();
        let sheet = top_sheet("sheet", 12.);
        put(&mut base, vec![stock("left"), sheet, stock("right")]);
        if let Some((name, painted)) = linked {
            base.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Initialize(DocumentLayerV2 {
                id: uid(1), name: "Mixed roots".into(), parent: None, material: None,
                color: [0; 4], plot_color: [0; 4], plot_weight_mm: 0.,
                visible: true, locked: false, expanded: true,
            }) }).unwrap();
            base.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Attach(vec![
                DocumentObjectV2 {
                    id: uid(2), name: name.into(), owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal, layer: uid(1), material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: DocumentGeometryV2::SessionEntity { id: id(name) },
                },
            ]) }).unwrap();
            if painted {
                base.execute(Cmd::DocumentEdit { edit: DocumentEditV2::Paint(PaintV2 {
                    initialize: None, attach: vec![], material: Some(mixed_face_test_material()),
                    targets: vec![PaintTargetV2::Face { id: uid(2), face: "f1".into() }],
                }) }).unwrap();
            }
        }
        let before = base.export_checkpoint_json().unwrap();
        let mut expected = None;
        for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
            let mut live = KernelSessionV2::import_checkpoint_json("branch", &before).unwrap();
            let result = live.execute(Cmd::RemoveFaces {
                targets: order.map(|i| targets[i].clone()).to_vec(),
            }).unwrap();
            let KernelOutputV2::Edited { change } = result.output else { panic!("mixed edit did not publish"); };
            assert_eq!(result.revision, result.base_revision + 1);
            assert_eq!(change.upserted, vec![id("left"), id("right")]);
            assert_eq!(change.removed, vec![id("sheet")]);
            assert_eq!(change.document_changed, matches!(linked, Some(("sheet", _) | ("left", true))));
            let left = live.body(&id("left")).unwrap();
            let right = live.body(&id("right")).unwrap();
            assert_eq!(left.shells[0].kind, ShellKind::Open);
            assert_eq!(right.shells[0].kind, ShellKind::Open);
            assert!(live.entity(&id("sheet")).is_none());
            match linked {
                None => assert!(live.document_graph().is_none()),
                Some(("sheet", _)) => assert!(live.document_graph().unwrap().objects.is_empty()),
                Some((_, true)) => {
                    let graph = live.document_graph().unwrap();
                    assert_eq!(graph.objects, base.document_graph().unwrap().objects);
                    assert!(graph.materials[0].face_bindings.is_empty());
                }
                Some((_, false)) => assert_eq!(live.document_graph(), base.document_graph()),
            }
            let checkpoint = live.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("cold-branch", &checkpoint).unwrap();
            assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
            cold.execute(Cmd::Undo {}).unwrap();
            assert_eq!(cold.document_graph(), base.document_graph());
            assert_eq!(cold.body(&id("sheet")).unwrap(), base.body(&id("sheet")).unwrap());
            cold.execute(Cmd::Redo {}).unwrap();
            assert_eq!(cold.document_graph(), live.document_graph());
            assert_eq!(cold.body(&id("left")).unwrap(), left);
            assert_eq!(cold.body(&id("right")).unwrap(), right);
            let actual = (change, live.document_graph().cloned(), left.clone(), right.clone());
            if let Some(previous) = &expected {
                assert_eq!(previous, &actual);
            } else {
                expected = Some(actual);
            }
        }
    }
}
