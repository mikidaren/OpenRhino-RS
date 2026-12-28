//! Standard native definition/member/occurrence proof. The fixture is
//! independently authored synthetic geometry, not an arbitrary placed root.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::KernelEntityV2,
        measure,
        session::KernelSessionV2,
        session_document::{
            DocumentGeometryV2, DocumentGraphV2, DocumentObjectModeV2, DocumentOwnerV2,
        },
        RigidPlacement,
    },
    io_3dm_v2::{
        import_native_3dm_document_at, prepare_native_3dm_document, write_native_3dm_document,
        Native3dmWriteVersion,
    },
};

const SOURCE: &[u8] = include_bytes!("fixtures/g3_native_occurrence/author-m-v7.3dm");
const THICKNESS: f64 = 5. / 1024.;

fn source_graph() -> DocumentGraphV2 {
    let (graph, entities) = prepare_native_3dm_document(SOURCE).unwrap();
    assert!(
        entities.is_empty(),
        "an occurrence is not a model root B-Rep"
    );
    assert_eq!((graph.unit_system, graph.metres_per_unit), (4, 1.));
    assert_eq!(graph.definitions.len(), 1);
    assert_eq!(graph.objects.len(), 1);
    assert_eq!(graph.instances.len(), 3);
    assert!(!graph.source_omissions.is_empty());
    let member = &graph.objects[0];
    assert_eq!(graph.definitions[0].members, [member.id.clone()]);
    assert_eq!(
        member.owner,
        DocumentOwnerV2::Definition {
            id: graph.definitions[0].id.clone()
        }
    );
    let DocumentGeometryV2::DefinitionEntity { entity } = &member.geometry else {
        panic!("only local definition geometry may be exported")
    };
    // Document UUID text and geometry's archive-byte handle are separate
    // namespaces, linked by the documented little-endian native UUID bytes.
    let native_handle = uuid::Uuid::parse_str(&member.id.0)
        .unwrap()
        .to_bytes_le()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert_eq!(entity.id().0, native_handle);
    let body = entity.body().unwrap();
    assert_eq!(
        body.placement,
        RigidPlacement::try_from(Plane::xy()).unwrap()
    );
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (8, 12, 6)
    );
    let moments = measure::measure(body).unwrap();
    assert_eq!(
        (moments.volume, moments.area),
        (2. * THICKNESS, 4. + 6. * THICKNESS)
    );
    graph
}

// Explicit separate authored graph for the supported projection of our own
// synthetic geometry. The original archive has unknown opaque records and
// remains non-rewritable. This test neither purports to preserve these
// records nor changes its actual imported session or production writer.
fn authored_graph(source: &DocumentGraphV2, unit: u32, factor: f64) -> DocumentGraphV2 {
    let mut instances = source.instances.clone();
    for instance in &mut instances {
        instance.native_transform = instance.metre_transform;
        for axis in 0..3 {
            let x = instance.metre_transform[axis][3];
            let n = x / factor;
            assert_eq!(n * factor, x);
            instance.native_transform[axis][3] = n;
        }
    }
    let translations = instances
        .iter()
        .map(|r| r.metre_transform[0][3])
        .collect::<Vec<_>>();
    assert_eq!(translations, [THICKNESS, 1e7 + THICKNESS, 1e8 + THICKNESS]);
    for instance in &instances {
        assert_eq!(instance.definition, source.definitions[0].id);
        assert_eq!(instance.owner, DocumentOwnerV2::Model);
        assert_eq!(instance.metre_transform[0][..3], [0., -1., 0.]);
        assert_eq!(instance.metre_transform[1][..3], [1., 0., 0.]);
        assert_eq!(instance.metre_transform[2][..3], [0., 0., 1.]);
        assert_eq!(instance.metre_transform[3], [0., 0., 0., 1.]);
    }
    DocumentGraphV2 {
        schema: source.schema,
        unit_system: unit,
        metres_per_unit: factor,
        source_omissions: vec![],
        layers: source.layers.clone(),
        materials: source.materials.clone(),
        groups: source.groups.clone(),
        definitions: source.definitions.clone(),
        objects: source.objects.clone(),
        instances,
    }
}

#[test]
fn native_standard_graph_keeps_survey_occurrences_and_local_solid_v7_v8() {
    let source = source_graph();
    let mut imported = KernelSessionV2::new("external-source").unwrap();
    import_native_3dm_document_at(SOURCE, &mut imported, 0).unwrap();
    let saved = imported.export_checkpoint_json().unwrap();
    for version in [Native3dmWriteVersion::V7, Native3dmWriteVersion::V8] {
        assert!(write_native_3dm_document(&imported, version).is_err());
    }
    assert_eq!(saved, imported.export_checkpoint_json().unwrap());
    for (unit, factor, name) in [(4, 1., "m"), (2, 0.001, "mm")] {
        let graph = authored_graph(&source, unit, factor);
        let mut authored = KernelSessionV2::new("explicit-native-graph").unwrap();
        authored
            .import_document_atomic_at(0, graph.clone(), vec![])
            .unwrap();
        let untouched = authored.export_checkpoint_json().unwrap();
        for (version, number) in [
            (Native3dmWriteVersion::V7, 7),
            (Native3dmWriteVersion::V8, 8),
        ] {
            let bytes = write_native_3dm_document(&authored, version).unwrap();
            let mut cold = KernelSessionV2::new("native-cold").unwrap();
            import_native_3dm_document_at(&bytes, &mut cold, 0).unwrap();
            let mut expected = graph.clone();
            let actual = cold.document_graph().unwrap();
            // The writer's own required empty history wrapper is the
            // only wire bookkeeping omission on its newly authored bytes.
            let [omission] = actual.source_omissions.as_slice() else {
                panic!("unexpected native output omissions")
            };
            assert_eq!((omission.type_code, omission.byte_length), (0x10000026, 12));
            expected.source_omissions = actual.source_omissions.clone();
            assert_eq!(actual, &expected);
            assert!(cold.entities().next().is_none());
            assert_eq!(write_native_3dm_document(&cold, version).unwrap(), bytes);
            assert_eq!(authored.export_checkpoint_json().unwrap(), untouched);
            if let Some(dir) = std::env::var_os("TOMO_G3_NATIVE_OCCURRENCE_WITNESSES") {
                std::fs::write(
                    std::path::Path::new(&dir)
                        .join(format!("native-occurrence-{name}-v{number}.3dm")),
                    bytes,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn native_occurrence_unit_conversion_and_ordinary_placed_root_fail_atomically() {
    let source = source_graph();
    let mut graph = authored_graph(&source, 2, 0.001);
    let m = 100000000.00000024f64;
    let native = m / graph.metres_per_unit;
    assert_ne!(native * graph.metres_per_unit, m);
    graph.instances[2].native_transform[0][3] = native;
    graph.instances[2].metre_transform[0][3] = m;
    let mut invalid = KernelSessionV2::new("inexact-mm-origin").unwrap();
    let before = invalid.export_checkpoint_json().unwrap();
    assert!(invalid.import_document_atomic_at(0, graph, vec![]).is_err());
    assert_eq!(before, invalid.export_checkpoint_json().unwrap());

    // A placed ordinary root has different semantics from a native
    // occurrence. No implicit definition/occurrence conversion is allowed.
    for (unit, factor) in [(4, 1.), (2, 0.001)] {
        let mut root_graph = authored_graph(&source, unit, factor);
        let DocumentGeometryV2::DefinitionEntity { entity } = &root_graph.objects[0].geometry
        else {
            unreachable!()
        };
        let mut body = entity.body().unwrap().clone();
        body.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(1e7, 2., 3.),
            ..Plane::xy()
        })
        .unwrap();
        let root = KernelEntityV2::Body { body };
        root_graph.definitions.clear();
        root_graph.instances.clear();
        root_graph.groups.clear();
        root_graph.objects[0].owner = DocumentOwnerV2::Model;
        root_graph.objects[0].mode = DocumentObjectModeV2::Normal;
        root_graph.objects[0].geometry = DocumentGeometryV2::SessionEntity { id: root.id() };
        let mut session = KernelSessionV2::new("ordinary-placed-root").unwrap();
        session
            .import_document_atomic_at(0, root_graph, vec![root])
            .unwrap();
        let saved = session.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7, Native3dmWriteVersion::V8] {
            assert!(write_native_3dm_document(&session, version).is_err());
            assert_eq!(saved, session.export_checkpoint_json().unwrap());
        }
    }
}

#[test]
fn selected_native_occurrence_reads_large_valid_checkpoint_without_widening_other_inputs() {
    use std::{fs, process::Command};
    use tomo_nurbs::brep::v2::{
        command::KernelCommandV2,
        session_document::{DocumentEditV2, DocumentIdV2, LayerEditV2},
    };
    let dir = std::env::temp_dir().join(format!("tomo-occurrence-large-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    let mut g = authored_graph(&source_graph(), 4, 1.);
    let selected = g.instances[0].id.clone();
    let layer = g.layers[0].id.clone();
    // Real linked instances and layer edit history, not arbitrary byte padding.
    for i in 0..256 {
        let mut row = g.instances[0].clone();
        row.id = DocumentIdV2(format!("e2cc0000-0000-4000-8000-{i:012x}"));
        row.name = format!("Generated occurrence {i}");
        row.metre_transform[0][3] = 10. + i as f64 * 3.;
        row.native_transform = row.metre_transform;
        g.instances.push(row);
    }
    let mut s = KernelSessionV2::new("large-linked-native-history").unwrap();
    s.import_document_atomic_at(0, g, vec![]).unwrap();
    for i in 0..100 {
        s.execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Layer(vec![LayerEditV2::Rename {
                id: layer.clone(),
                name: format!("Edited layer {i}"),
            }]),
        })
        .unwrap();
    }
    // Deliberately retain the old large-carrier path to verify the legacy
    // checkpoint admission ceiling now that ordinary saving is compact.
    let bytes = s.export_checkpoint_json_legacy().unwrap();
    assert!(
        bytes.len() > 8 * 1024 * 1024 && bytes.len() < 64 * 1024 * 1024,
        "{}",
        bytes.len()
    );
    fs::write(dir.join("history.json"), &bytes).unwrap();
    let run = |input: &str, rev: String| {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&dir)
            .args([
                "kernel",
                "3dm-occurrences",
                input,
                "--root",
                &selected.0,
                "--expect-revision",
                &rev,
                "--limit",
                "16",
            ])
            .output()
            .unwrap()
    };
    let result = run("history.json", s.revision().to_string());
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let actual: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        actual["leaves"],
        serde_json::to_value(s.resolve_document_occurrence_leaves(&selected, 16).unwrap()).unwrap()
    );
    let factorized = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .current_dir(&dir)
        .args([
            "kernel",
            "3dm-occurrences",
            "history.json",
            "--root",
            &selected.0,
            "--expect-revision",
            &s.revision().to_string(),
            "--limit",
            "16",
            "--factorized",
        ])
        .output()
        .unwrap();
    assert!(
        factorized.status.success(),
        "{}",
        String::from_utf8_lossy(&factorized.stderr)
    );
    let chain: serde_json::Value = serde_json::from_slice(&factorized.stdout).unwrap();
    assert_eq!(chain["representation"], "factorized_metre_affine_chain");
    assert_eq!(
        chain["leaves"],
        serde_json::to_value(
            s.resolve_document_occurrence_factors(&selected, 16)
                .unwrap()
        )
        .unwrap()
    );
    assert!(actual.get("representation").is_none());
    // The new, compact ordinary checkpoint carries the identical history;
    // the same CLI occurrence query works on both stored formats.
    let compact = s.export_checkpoint_json().unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&compact).unwrap()["schema"], "tomo.session-history/7");
    assert!(compact.len() < bytes.len());
    fs::write(dir.join("compact-history.json"), &compact).unwrap();
    let compact_result = run("compact-history.json", s.revision().to_string());
    assert!(compact_result.status.success(), "{}", String::from_utf8_lossy(&compact_result.stderr));
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&compact_result.stdout).unwrap(), actual);
    assert_eq!(fs::read(dir.join("compact-history.json")).unwrap(), compact.as_bytes());
    assert_eq!(
        fs::read(dir.join("history.json")).unwrap(),
        bytes.as_bytes()
    );
    assert!(!run("history.json", (s.revision() - 1).to_string())
        .status
        .success());
    // Explicit checkpoints must still refuse a byte beyond the established
    // native checkpoint ceiling, and raw archives retain their old ceiling.
    fs::File::create(dir.join("oversize.json"))
        .unwrap()
        .set_len(128 * 1024 * 1024 + 1)
        .unwrap();
    let refuse = run("oversize.json", s.revision().to_string());
    assert!(!refuse.status.success());
    assert!(String::from_utf8_lossy(&refuse.stderr).contains("134217728"));
    fs::File::create(dir.join("oversize.3dm"))
        .unwrap()
        .set_len(8 * 1024 * 1024 + 1)
        .unwrap();
    let refuse = run("oversize.3dm", s.revision().to_string());
    assert!(!refuse.status.success());
    assert!(String::from_utf8_lossy(&refuse.stderr).contains("8388608"));
}
