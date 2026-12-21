use super::*;
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{create_vff, VffCreateOptions};
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelCommandV2, KernelOutputV2};

/// Two placements of one shared prism definition: inside a component, and
/// directly at the scene root. Bytes are a real VFF SKP, not display data.
fn file(reflect_second: bool) -> Vec<u8> {
    scene(reflect_second, false)
}

fn scene(reflect_second: bool, parent_has_solid: bool) -> Vec<u8> {
    scene_reflections(reflect_second, parent_has_solid, false)
}
fn scene_reflections(
    reflect_second: bool,
    parent_has_solid: bool,
    reflect_nested: bool,
) -> Vec<u8> {
    let mut doc = create_vff(VffCreateOptions::default()).unwrap();
    let mut prism = doc
        .add_component_definition("panel", &DefinitionOptions::default())
        .unwrap();
    let v = [
        [0., 0., 0.],
        [4., 0., 0.],
        [0., 3., 0.],
        [0., 0., 2.],
        [4., 0., 2.],
        [0., 3., 2.],
    ];
    for row in [
        &[0, 2, 1][..],
        &[3, 4, 5],
        &[0, 1, 4, 3],
        &[1, 2, 5, 4],
        &[2, 0, 3, 5],
    ] {
        prism
            .add_face(
                &row.iter().map(|&i| v[i]).collect::<Vec<_>>(),
                &FaceOptions::default(),
            )
            .unwrap();
    }
    let leaf = prism.close().unwrap();
    let mut pair = doc
        .add_component_definition("assembly", &DefinitionOptions::default())
        .unwrap();
    if parent_has_solid {
        for row in [
            &[0, 2, 1][..],
            &[3, 4, 5],
            &[0, 1, 4, 3],
            &[1, 2, 5, 4],
            &[2, 0, 3, 5],
        ] {
            pair.add_face(
                &row.iter()
                    .map(|&i| [v[i][0] * 2., v[i][1], v[i][2]])
                    .collect::<Vec<_>>(),
                &FaceOptions::default(),
            )
            .unwrap();
        }
    }
    pair.add_instance(
        &leaf,
        &InstanceOptions {
            translation: [4., 0., 0.],
            matrix3x3: reflect_nested.then_some([-1., 0., 0., 0., 1., 0., 0., 0., 1.]),
            ..Default::default()
        },
    )
    .unwrap();
    let parent = pair.close().unwrap();
    doc.add_instance(
        &parent,
        &InstanceOptions {
            translation: [0., 0., 8.],
            matrix3x3: reflect_nested.then_some([-1., 0., 0., 0., 1., 0., 0., 0., 1.]),
            ..Default::default()
        },
    )
    .unwrap();
    doc.add_instance(
        &leaf,
        &InstanceOptions {
            translation: [0., 8., 0.],
            matrix3x3: reflect_second.then_some([-1., 0., 0., 0., 1., 0., 0., 0., 1.]),
            ..Default::default()
        },
    )
    .unwrap();
    doc.to_bytes().unwrap()
}

#[test]
fn skp_exact_batch_vff_nested_repeated_definition_one_undo_redo() {
    let bytes = file(false);
    let opts = SkpImportOptions::default();
    let mut s = KernelSessionV2::new("scene").unwrap();
    let r = import_skp_exact_batch_at(&mut s, 0, "assembly/1", &bytes, &opts).unwrap();
    assert_eq!(
        (
            r.change.base_revision,
            r.change.revision,
            s.history_depths()
        ),
        (0, 1, (1, 0))
    );
    assert_eq!(r.sources.len(), 2);
    let nested = r.sources.iter().find(|s| s.path.len() == 2).unwrap();
    let direct = r.sources.iter().find(|s| s.path.len() == 1).unwrap();
    assert_ne!(direct.body, nested.body);
    assert_eq!(nested.path[1].definition, direct.path[0].definition);
    assert_eq!(nested.faces.len(), 5);
    assert_eq!(direct.edges.len(), 9);
    assert_eq!(nested.vertices.len(), 6);
    assert_eq!(
        s.body(&EntityIdV2::from(&nested.body))
            .unwrap()
            .placement
            .frame()
            .origin,
        Vec3::new(4. * METRES_PER_INCH, 0., 8. * METRES_PER_INCH)
    );
    assert_eq!(
        s.body(&EntityIdV2::from(&direct.body))
            .unwrap()
            .placement
            .frame()
            .origin,
        Vec3::new(0., 8. * METRES_PER_INCH, 0.)
    );
    let before: Vec<_> = s.entities().map(|(_, e)| e.clone()).collect();
    assert_eq!(before.len(), 2);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!((s.entities().count(), s.history_depths()), (0, (0, 1)));
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        s.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
        before
    );
    let mut fresh = KernelSessionV2::new("different incarnation").unwrap();
    assert_eq!(
        import_skp_exact_batch_at(&mut fresh, 0, "assembly/1", &bytes, &opts)
            .unwrap()
            .sources,
        r.sources
    );
}

#[test]
fn skp_exact_batch_unsupported_second_body_preserves_redo_and_preview() {
    let mut s = KernelSessionV2::new("scene").unwrap();
    let opts = SkpImportOptions::default();
    let edit = KernelCommandV2::Line {
        id: EntityIdV2("line".into()),
        start: Vec3::new(0., 0., 0.),
        end: Vec3::new(1., 0., 0.),
    };
    s.execute(edit.clone()).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let preview = s
        .execute(KernelCommandV2::Preview {
            owner: "owner".into(),
            base_revision: 2,
            edit: Box::new(KernelCommandV2::Line {
                id: EntityIdV2("candidate".into()),
                start: Vec3::new(0., 0., 0.),
                end: Vec3::new(1., 0., 0.),
            }),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = preview.output else {
        panic!("expected preview")
    };
    let err = import_skp_exact_batch_at(&mut s, 2, "refusal", &file(true), &opts).unwrap_err();
    assert!(
        matches!(&err,SkpBatchImportError::Unsupported{reason,..} if reason.contains("reflects")),
        "{err:?}"
    );
    assert_eq!(
        (
            s.revision(),
            s.history_depths(),
            s.entities().count(),
            s.active_preview()
        ),
        (2, (0, 1), 0, Some(&lease))
    );
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.entities().count(), 1);
    import_skp_exact_batch_at(&mut s, 3, "refusal", &file(false), &opts).unwrap();
    assert_eq!(s.entities().count(), 3);
}

#[test]
fn skp_exact_batch_late_id_collision_stale_and_amplification_fail_closed() {
    let opts = SkpImportOptions::default();
    let bytes = file(false);
    let mut probe = KernelSessionV2::new("probe").unwrap();
    let ids = import_skp_exact_batch_at(&mut probe, 0, "same", &bytes, &opts)
        .unwrap()
        .sources;
    let mut s = KernelSessionV2::new("scene").unwrap();
    s.execute(KernelCommandV2::Line {
        id: EntityIdV2::from(&ids[1].body),
        start: Vec3::new(0., 0., 0.),
        end: Vec3::new(2., 0., 0.),
    })
    .unwrap();
    let err = import_skp_exact_batch_at(&mut s, 1, "same", &bytes, &opts).unwrap_err();
    assert!(
        matches!(&err,SkpBatchImportError::Session(KernelSessionErrorV2::DuplicateEntity(id)) if id==&EntityIdV2::from(&ids[1].body))
    );
    assert!(s.entity(&EntityIdV2::from(&ids[0].body)).is_none());
    assert_eq!((s.revision(), s.history_depths()), (1, (1, 0)));
    assert!(matches!(
        import_skp_exact_batch_at(&mut s, 0, "same", &bytes, &opts),
        Err(SkpBatchImportError::Session(
            KernelSessionErrorV2::StaleRevision { .. }
        ))
    ));
    let tiny = SkpImportOptions {
        max_vertices: 8,
        ..Default::default()
    };
    assert!(matches!(
        import_skp_exact_batch_at(&mut s, 1, "lots", &bytes, &tiny),
        Err(SkpBatchImportError::Decode(SkpError::BudgetExceeded(_)))
    ));
    assert_eq!((s.revision(), s.history_depths()), (1, (1, 0)));
}

#[test]
fn skp_exact_batch_imports_distinct_definitions_and_nested_contents_together() {
    let bytes = scene(false, true);
    let mut s = KernelSessionV2::new("assembly").unwrap();
    let receipt = import_skp_exact_batch_at(&mut s, 0, "set", &bytes, &Default::default()).unwrap();
    assert_eq!((receipt.sources.len(), s.history_depths()), (3, (1, 0)));
    let defs: BTreeSet<_> = receipt
        .sources
        .iter()
        .map(|x| x.path.last().unwrap().definition)
        .collect();
    let ids: BTreeSet<_> = receipt.sources.iter().map(|x| &x.body).collect();
    assert_eq!((defs.len(), ids.len()), (2, 3));
    let mut volumes: Vec<_> = receipt
        .sources
        .iter()
        .map(|r| {
            tomo_nurbs::brep::v2::measure::measure(s.body(&EntityIdV2::from(&r.body)).unwrap())
                .unwrap()
                .volume
        })
        .collect();
    volumes.sort_by(f64::total_cmp);
    for (actual, inch3) in volumes.into_iter().zip([12., 12., 24.]) {
        assert!((actual - inch3 * METRES_PER_INCH.powi(3)).abs() < 1e-15);
    }
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
}

#[test]
fn skp_exact_batch_stateless_plan_matches_direct_commit_without_a_shadow_session() {
    let bytes = scene(false, true);
    let opts = SkpImportOptions::default();
    let plan = prepare_skp_exact_batch("handoff", &bytes, &opts).unwrap();
    let mut session = KernelSessionV2::new("single owning session").unwrap();
    let receipt = import_skp_exact_batch_at(&mut session, 0, "handoff", &bytes, &opts).unwrap();
    assert_eq!(receipt.sources, plan.sources);
    assert_eq!(plan.bodies.len(), 3);
    for (body, row) in plan.bodies.iter().zip(&plan.sources) {
        assert_eq!(body.id, row.body);
        // Only opaque Rust-generated archives cross the transport; no JS
        // float/int coercion or mesh-shaped exchange format.
        let archive = serde_json::to_string(body).unwrap();
        let decoded = tomo_nurbs::brep::v2::migrate::decode_v2_json(&archive).unwrap();
        assert_eq!(&decoded, body);
        assert_eq!(session.body(&EntityIdV2::from(&row.body)).unwrap(), body);
    }
    assert!(prepare_skp_exact_batch("handoff", &file(true), &opts).is_err());
}

#[test]
fn j2_native_vff_cardinal_mirror_and_double_mirror_exact_occurrences() {
    let bytes = scene_reflections(true, false, true);
    let opts = SkpImportOptions::default();
    let decoded = crate::inspect_skp_exact_vff(&bytes, &opts).unwrap();
    assert!(decoded.diagnostics.is_empty());
    assert!(crate::prepare_skp_exact_vff_batch("mirror", &bytes, &opts).is_err());
    let plan =
        crate::prepare_skp_exact_vff_batch_with_profile("mirror", &bytes, &opts, true).unwrap();
    assert_eq!(plan.bodies.len(), 2);
    for (body, source) in plan.bodies.iter().zip(&plan.sources) {
        assert_eq!(
            (
                source.vertices.len(),
                source.edges.len(),
                source.faces.len()
            ),
            (6, 9, 5)
        );
        validate(body, 1e-9).unwrap();
        let leaf = decoded
            .definitions
            .get(&source.path.last().unwrap().definition)
            .unwrap();
        for (native, vertex_id) in &source.vertices {
            let p = leaf.vertices_m[native];
            let want = if source.path.len() == 1 {
                Vec3::new(-p[0], p[1] + 8. * METRES_PER_INCH, p[2])
            } else {
                Vec3::new(
                    p[0] - 4. * METRES_PER_INCH,
                    p[1],
                    p[2] + 8. * METRES_PER_INCH,
                )
            };
            let vertex = body.vertices.iter().find(|v| &v.id == vertex_id).unwrap();
            let got = body.placement.world_point(vertex.position).unwrap();
            assert!(got.distance(want) < 1e-12, "{got:?} vs {want:?}");
        }
    }
    let mut s = KernelSessionV2::new("mirror").unwrap();
    s.import_bodies_atomic_at(0, plan.bodies).unwrap();
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 2);
}
