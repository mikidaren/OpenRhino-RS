//! Whole owner lifecycle: same project, real native editing, deterministic
//! local protocol fixtures, managed history/IFC source storage and a genuine
//! continuation of a still-pending source-only professional task.
//! Reproduce with a freshly built/pinned native `tomo3d` and local curl:
//! `TOMO_DWG_SYNTHETIC_FIXTURE_OUT=/new/source.dwg cargo test -p tomo-cad
//! --lib actual_binary_dwg_reference_curves_and_native_circle_extrusion`.
//! Set TOMOAI_HOST_TEST_NATIVE, TOMOAI_HOST_TEST_CURL, TOMOAI_HOST_TEST_DWG,
//! and TOMOAI_HOST_TEST_ROOT (new output directory), then run
//! `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
//! actual_manual_ai_alternation_same_project_cold_continuation -- --ignored --nocapture`.
//! Pure CAD companion: `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
//! --no-default-features --lib kernel_session_v2_manual_ai_fixture`.
use super::{
    continued_model::{resume_pending, start_pending},
    manual_ai_oracle::{assert_ifc_source_roundtrip, assert_native_transition},
    manual_ai_selected::{selected_cycle, LocalSelectedOperation},
    *,
};
use crate::kernel_session_v2_manual_ai_fixture::ManualAiFixture;
use tomo_nurbs::brep::v2::session_document::{DocumentGeometryV2, DocumentOwnerV2};

fn current_scope(f: &ManualAiFixture) -> AgentSource {
    AgentSource {
        document_id: f.document_id.clone(),
        revision: f.revision,
        selection_ids: vec![],
        selection_version: Some(f.revision + 1),
        plane_version: Some(1),
    }
}

// Count actual represented solid bodies, including each occurrence of shared
// definition geometry. No count derived from the emitted IFC file.
fn native_material_body_count(f: &ManualAiFixture) -> usize {
    let session = f.session();
    let mut count = session
        .entities()
        .filter(|(_, e)| e.body().is_some())
        .count();
    if let Some(graph) = session.document_graph() {
        let roots = graph
            .instances
            .iter()
            .filter(|row| row.owner == DocumentOwnerV2::Model)
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        if !roots.is_empty() {
            for leaf in session
                .resolve_document_occurrence_factors_batch(&roots, 32768)
                .unwrap()
            {
                let object = graph
                    .objects
                    .iter()
                    .find(|row| row.id == leaf.object_id)
                    .unwrap();
                let solid = match &object.geometry {
                    DocumentGeometryV2::DefinitionEntity { entity } => entity.body().is_some(),
                    DocumentGeometryV2::SessionEntity { id } => session.body(id).is_ok(),
                };
                count += usize::from(solid);
            }
        }
    }
    count
}

fn projected_ifc(f: &ManualAiFixture) -> (Vec<u8>, Value) {
    let source: Value = serde_json::from_str(&f.ifc_sources).unwrap();
    let texts = source
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["sourceUtf8"].clone())
        .collect::<Vec<_>>();
    let result = f.call(json!({"op":"export_exact","expectedRevision":f.revision,
        "export":{"format":"ifc","bimSources":texts}}));
    let projection = result["result"]["nativeBlockGeometryProjection"].clone();
    assert_eq!(projection["scope"], "detached_exact_geometry");
    assert_eq!(projection["nativeBlockLinksRetainedInProject"], true);
    assert_eq!(projection["ifcBlockLinksRetained"], false);
    assert_eq!(projection["sourceRevision"], f.revision);
    let bytes = STANDARD
        .decode(result["result"]["bytesBase64"].as_str().unwrap())
        .unwrap();
    let parsed =
        tomo_cad::ifc4::read_ifc4_planar_exchange(std::str::from_utf8(&bytes).unwrap()).unwrap();
    let occurrences = projection["occurrences"].as_array().unwrap();
    assert!(!occurrences.is_empty());
    for projected in occurrences {
        let occurrence = parsed
            .model
            .occurrences
            .iter()
            .find(|row| row.uuid == projected["exportObject"].as_str().unwrap())
            .expect("all native block leaf GUIDs");
        let body = parsed
            .bodies
            .iter()
            .find(|b| b.id == occurrence.body_id)
            .unwrap();
        let volume = tomo_nurbs::brep::v2::measure::measure(body).unwrap().volume;
        assert!((volume - projected["volumeM3"].as_f64().unwrap()).abs() <= 1e-8);
        assert!(projected["maxWorldPlacementResidualM"].as_f64().unwrap() <= 1e-9);
    }
    (bytes, projection)
}

fn projected_3dm(f: &ManualAiFixture) -> (Vec<u8>, Value) {
    let result = f.call(json!({"op":"export_exact","expectedRevision":f.revision,
        "export":{"format":"3dm","version":8}}));
    let receipt = result["result"]["nativeLooseGeometryProjection"].clone();
    assert_eq!(receipt["scope"], "detached_native_document_attributes");
    assert_eq!(receipt["sourceRevision"], f.revision);
    assert_eq!(receipt["nativeBlockLinksRetainedInProject"], true);
    let bytes = STANDARD
        .decode(result["result"]["bytesBase64"].as_str().unwrap())
        .unwrap();
    let (graph, entities) = tomo_nurbs::io_3dm_v2::prepare_native_3dm_document(&bytes).unwrap();
    let expected =
        tomo_nurbs::brep::v2::workbench_exchange::export_scope(&f.session(), None, None).unwrap();
    let wanted = expected.document_graph().unwrap();
    assert_eq!(graph.instances.len(), wanted.instances.len());
    for row in &wanted.instances {
        let actual = graph
            .instances
            .iter()
            .find(|r| r.id == row.id)
            .expect("native Block occurrence");
        assert_eq!(actual.definition, row.definition);
        assert_eq!(actual.metre_transform, row.metre_transform);
    }
    assert_eq!(graph.definitions.len(), wanted.definitions.len());
    for row in &wanted.definitions {
        let actual = graph
            .definitions
            .iter()
            .find(|r| r.id == row.id)
            .expect("native Block definition");
        assert_eq!(actual.members, row.members);
    }
    assert_eq!(graph.objects.len(), wanted.objects.len());
    for row in &wanted.objects {
        let actual = graph
            .objects
            .iter()
            .find(|r| r.id == row.id)
            .expect("native object identity");
        assert_eq!(actual.owner, row.owner);
        assert_eq!(actual.layer, row.layer);
        assert_eq!(actual.material, row.material);
    }
    assert_eq!(entities.len(), expected.entities().count());
    for entity in entities {
        let old = expected
            .entity(&entity.id())
            .expect("native entity identity");
        let a = old.body().expect("native original solid");
        let b = entity.body().expect("native exported solid");
        assert_eq!(
            a.vertices.iter().map(|v| &v.id).collect::<Vec<_>>(),
            b.vertices.iter().map(|v| &v.id).collect::<Vec<_>>()
        );
        let a = tomo_nurbs::brep::v2::measure::measure(a).unwrap();
        let b = tomo_nurbs::brep::v2::measure::measure(b).unwrap();
        assert!((a.volume - b.volume).abs() <= 1e-8);
        assert!(a.centroid.distance(b.centroid) <= 1e-8);
    }
    (bytes, receipt)
}

fn write_artifact(root: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    let path = root.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap();
    file.write_all(bytes.as_ref()).unwrap();
}

#[test]
#[ignore = "actual pinned native carrier, curl and synthetic DWG; only loopback provider, no remote"]
fn actual_manual_ai_alternation_same_project_cold_continuation() {
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let native = path("TOMOAI_HOST_TEST_NATIVE");
    let curl = path("TOMOAI_HOST_TEST_CURL");
    let drawing = path("TOMOAI_HOST_TEST_DWG");
    let evidence = path("TOMOAI_HOST_TEST_ROOT");
    assert!(evidence.is_absolute() && !evidence.exists());
    fs::create_dir(&evidence).unwrap();

    let mut f = ManualAiFixture::new();
    let original_source = f.ifc_sources.clone();
    let original_doc = f.document_id.clone();
    let initial = f.checkpoint();
    write_artifact(&evidence, "01-manual-initial.json", &initial);
    write_artifact(&evidence, "ifc-sources.json", &original_source);
    let host = TomoAiDesktopHost::new(&f.app_data).unwrap();

    // The first AI edit is a real selected native array, not an isolated
    // scene replacement. The four returned IDs must be new native loose solids.
    let array = selected_cycle(
        &f.app_data,
        &host,
        &f.kernel,
        &f.document_id,
        f.revision,
        &f.column_id,
        LocalSelectedOperation::Array,
        &native,
        &curl,
    );
    assert_eq!(array.edited_ids.len(), 4);
    assert_eq!(array.revision, f.revision + 3);
    f.sync_revision(array.revision);
    let array_cp = f.checkpoint();
    let added = array
        .edited_ids
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    assert_native_transition(&initial, &array_cp, &[], &[], &added);
    write_artifact(&evidence, "02-ai-selected-array.json", &array_cp);
    write_artifact(
        &evidence,
        "02-ai-selected-array-receipt.json",
        serde_json::to_vec_pretty(&array.receipt).unwrap(),
    );

    // Manual follow-up on a genuinely AI-created solid.
    let ai_column = array.edited_ids[0].clone();
    f.execute(json!({"type":"move_mm","body":ai_column,"world_displacement_mm":[0,600,0]}));
    let saved_before = f.checkpoint();
    assert_native_transition(&array_cp, &saved_before, &[&ai_column], &[&ai_column], &[]);
    write_artifact(
        &evidence,
        "03-manual-edited-ai-created-column.json",
        &saved_before,
    );

    // This separate source task is deliberately stopped before publishing any
    // geometry. Only such pending DWG tasks are resumable in the pinned core.
    let pending = start_pending(
        &host,
        &f.kernel,
        &f.app_data,
        &native,
        &curl,
        &drawing,
        &current_scope(&f),
    );
    assert_eq!(f.checkpoint(), saved_before);
    drop(host);
    f.save_and_cold_reopen();
    assert_ne!(f.document_id, original_doc);
    assert_eq!(f.checkpoint(), saved_before);
    assert_eq!(f.ifc_sources, original_source);

    // An actual new manual opening move on the same persisted model, then a
    // true start_continued on the current native document/revision.
    f.move_window();
    let manual_cold = f.checkpoint();
    assert_native_transition(
        &saved_before,
        &manual_cold,
        &[&f.wall_id],
        &[&f.wall_id],
        &[],
    );
    write_artifact(&evidence, "04-cold-manual-wall-opening.json", &manual_cold);
    let host = TomoAiDesktopHost::new(&f.app_data).unwrap();
    let continued = resume_pending(pending, &host, &f.kernel, &current_scope(&f));
    assert_eq!(continued["revision"].as_u64(), Some(f.revision + 3));
    f.sync_revision(continued["revision"].as_u64().unwrap());
    assert_eq!(continued["actual_remote_calls"], 0);
    let after_continue = f.checkpoint();
    let new_entities = {
        let old = tomo_nurbs::brep::v2::session::KernelSessionV2::import_checkpoint_json(
            "cold-before-append",
            &manual_cold,
        )
        .unwrap();
        let after = f.session();
        after
            .entities()
            .filter(|(id, _)| old.entity(id).is_none())
            .map(|(id, _)| id.0.clone())
            .collect::<Vec<_>>()
    };
    let new_refs = new_entities.iter().map(String::as_str).collect::<Vec<_>>();
    assert_native_transition(&manual_cold, &after_continue, &[], &[], &new_refs);
    assert!(!continued["added_root_instance_ids"]
        .as_array()
        .unwrap()
        .is_empty());
    write_artifact(
        &evidence,
        "05-continued-native-append.json",
        &after_continue,
    );
    write_artifact(
        &evidence,
        "05-continued-native-append-receipt.json",
        serde_json::to_vec_pretty(&continued).unwrap(),
    );

    // The same AI-authored column is still an editable selected native object
    // after cold open and append. This is a fresh selected edit, not falsely
    // labeled a continuation of the previous, already-applied selected run.
    let moved = selected_cycle(
        &f.app_data,
        &host,
        &f.kernel,
        &f.document_id,
        f.revision,
        &ai_column,
        LocalSelectedOperation::Move,
        &native,
        &curl,
    );
    assert_eq!(moved.edited_ids, [ai_column.clone()]);
    assert_eq!(moved.revision, f.revision + 3);
    f.sync_revision(moved.revision);
    let final_cp = f.checkpoint();
    assert_native_transition(
        &after_continue,
        &final_cp,
        &[&ai_column],
        &[&ai_column],
        &[],
    );
    write_artifact(
        &evidence,
        "06-cold-ai-selected-move-receipt.json",
        serde_json::to_vec_pretty(&moved.receipt).unwrap(),
    );
    write_artifact(&evidence, "06-cold-ai-selected-move.json", &final_cp);

    let final_depth = f.session().history_depths();
    let native_solids = native_material_body_count(&f);
    assert!(native_solids >= 7);
    let (final_ifc, projection) = projected_ifc(&f);
    write_artifact(
        &evidence,
        "07-ifc-native-block-geometry-projection.json",
        serde_json::to_vec_pretty(&projection).unwrap(),
    );
    assert_ifc_source_roundtrip(&original_source, &f.ifc_sources, &final_ifc, native_solids);
    let (final_3dm, rhino_receipt) = projected_3dm(&f);
    write_artifact(&evidence, "07-final.3dm", &final_3dm);
    write_artifact(
        &evidence,
        "07-3dm-native-binding-projection.json",
        serde_json::to_vec_pretty(&rhino_receipt).unwrap(),
    );
    // Export must not write any geometry or alter history.
    assert_eq!(f.checkpoint(), final_cp);
    drop(host);
    f.save_and_cold_reopen();
    assert_eq!(f.checkpoint(), final_cp);
    assert_eq!(f.session().history_depths(), final_depth);
    let (cold_ifc, cold_projection) = projected_ifc(&f);
    assert_eq!(cold_ifc, final_ifc);
    assert_eq!(cold_projection, projection);
    let (cold_3dm, cold_3dm_receipt) = projected_3dm(&f);
    assert_eq!(cold_3dm, final_3dm);
    assert_eq!(cold_3dm_receipt, rhino_receipt);
    assert_ifc_source_roundtrip(&original_source, &f.ifc_sources, &final_ifc, native_solids);
    write_artifact(&evidence, "07-final-cold-native.json", &f.checkpoint());
    write_artifact(&evidence, "07-final.ifc", &final_ifc);
    // Preserve the actual managed project file from the trusted synthetic app-data
    // owner, not a hand-reassembled envelope.
    let project_files = fs::read_dir(f.app_data.join("native-exact-projects-v2"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().and_then(|s| s.to_str()) == Some("tomo"))
        .collect::<Vec<_>>();
    assert_eq!(project_files.len(), 1);
    write_artifact(
        &evidence,
        "07-final.tomo",
        fs::read(&project_files[0]).unwrap(),
    );
    write_artifact(&evidence, "proof.json", serde_json::to_vec_pretty(&json!({
        "local_protocol_fixture":true,
        "actual_remote_model_calls":0,
        "same_managed_project":true,
        "cold_reopens":2,
        "manual_wall_and_window_native":true,
        "manual_edit_ai_created_entity":ai_column,
        "actual_selected_array_new_entity_count":array.edited_ids.len(),
        "actual_pending_source_continuation":continued,
        "fresh_post_reopen_selected_edit":true,
        "revision":f.revision,"history_depths":final_depth,"native_material_bodies":native_solids,
        "ifc_source_sha256":digest(original_source.as_bytes()),
        "native_checkpoint_sha256":digest(final_cp.as_bytes()),
        "ifc_sha256":digest(&final_ifc),"ifc_native_block_projection":projection,"3dm_sha256":digest(&final_3dm),"3dm_native_binding_projection":rhino_receipt,
        "cold_reexport_byte_identical":true
    })).unwrap());
}
