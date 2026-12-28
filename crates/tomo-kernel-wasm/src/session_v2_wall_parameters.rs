//! Read the exact owner-bound wall parameter state. A query does not edit it.
use serde::Deserialize;
use tomo_nurbs::brep::v2::{
    edit::WallThicknessAxisV1,
    session::KernelSessionV2,
    session_document::{
        DefinitionWallThicknessBindingV1, DefinitionWallThicknessStateV1, DocumentIdV2,
    },
};
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Query {
    Bind {
        definition: DocumentIdV2,
        object: DocumentIdV2,
        axis: WallThicknessAxisV1,
    },
    Preview {
        binding: DefinitionWallThicknessBindingV1,
        expected_instances: Vec<DocumentIdV2>,
        new_thickness_mm: i64,
    },
    Read {
        binding: DefinitionWallThicknessBindingV1,
    },
}
pub(super) fn inspect(
    session: &KernelSessionV2,
    query: Query,
) -> Result<DefinitionWallThicknessStateV1, String> {
    match query {
        Query::Bind {
            definition,
            object,
            axis,
        } => session.inspect_definition_wall_thickness(&definition, &object, axis),
        Query::Preview {
            binding,
            expected_instances,
            new_thickness_mm,
        } => session.preview_definition_wall_thickness(
            &binding,
            expected_instances,
            new_thickness_mm,
        ),
        Query::Read { binding } => session.read_definition_wall_thickness(&binding),
    }
    .map_err(|e| e.to_string())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::session_v2::{
        native_project::{
            exact_archive::NativeExactProjectArchive, exact_store::NativeExactProjectFile,
        },
        run_session_command_v2, KernelDocumentRegistryV2,
    };
    use serde_json::{json, Value};
    use std::fs;
    use tomo_nurbs::brep::v2::{command::KernelCommandV2, session_document::*, BodyId};

    fn id(n: u64) -> DocumentIdV2 {
        DocumentIdV2(format!("12345678-9abc-4def-8234-{n:012x}"))
    }
    fn generic_wall_family() -> KernelSessionV2 {
        let mut seed = KernelSessionV2::new("wall-family-seed").unwrap();
        for (name, lo, hi) in [
            ("wall", [-120, 0, 0], [120, 6000, 3000]),
            ("protected", [2000, 0, 0], [2200, 6000, 3000]),
        ] {
            seed.execute(KernelCommandV2::BoxBoundsMm {
                id: BodyId(name.into()),
                min_mm: lo,
                max_mm: hi,
            })
            .unwrap();
        }
        let definition = id(2);
        let objects = ["wall", "protected"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| DocumentObjectV2 {
                id: id(3 + i as u64),
                name: name.into(),
                owner: DocumentOwnerV2::Definition {
                    id: definition.clone(),
                },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity {
                    entity: seed
                        .entity(&tomo_nurbs::brep::v2::command::EntityIdV2(name.into()))
                        .unwrap()
                        .clone().into(),
                },
            })
            .collect();
        let instances = [10., 20.]
            .into_iter()
            .enumerate()
            .map(|(i, x)| {
                let m = [
                    [1., 0., 0., x],
                    [0., 1., 0., 0.],
                    [0., 0., 1., 0.],
                    [0., 0., 0., 1.],
                ];
                DocumentInstanceV2 {
                    id: id(5 + i as u64),
                    name: format!("Wall instance {i}"),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    definition: definition.clone(),
                    layer: id(1),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    native_transform: m,
                    metre_transform: m,
                }
            })
            .collect();
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            layers: vec![DocumentLayerV2 {
                id: id(1),
                name: "Walls".into(),
                parent: None,
                material: None,
                color: [8, 16, 64, 0],
                plot_color: [8, 16, 64, 0],
                plot_weight_mm: 0.,
                visible: true,
                locked: false,
                expanded: true,
            }],
            materials: vec![],
            groups: vec![DocumentGroupV2 {
                id: id(7),
                name: "Wall family".into(),
                members: vec![id(5), id(6)],
            }],
            definitions: vec![DocumentDefinitionV2 {
                id: definition,
                name: "Wall family".into(),
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 4,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![id(3), id(4)],
            }],
            instances,
            objects,
        };
        let mut s = KernelSessionV2::new("wall-family").unwrap();
        s.import_document_atomic_at(0, graph, vec![]).unwrap();
        s
    }
    fn call(registry: &mut KernelDocumentRegistryV2, input: Value) -> Value {
        let r: Value =
            serde_json::from_str(&run_session_command_v2(registry, &input.to_string())).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r
    }
    fn query(registry: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, query: Value) -> Value {
        call(registry,json!({"protocolVersion":2,"documentId":doc,"expectedRevision":rev,"op":"inspect_definition_wall_thickness","query":query}))["result"]["state"].clone()
    }
    fn archive(registry: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
        call(
            registry,
            json!({"protocolVersion":2,"documentId":doc,"expectedRevision":rev,"op":"checkpoint"}),
        )["result"]["archive"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    fn exec(registry: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
        call(
            registry,
            json!({"protocolVersion":2,"documentId":doc,"expectedRevision":rev,"op":"execute","command":command}),
        )
    }
    #[test]
    fn real_saved_link_reopens_previews_applies_and_undoes_shared_wall() {
        let source = generic_wall_family();
        let original = source.document_graph().unwrap().clone();
        let cp = source.export_checkpoint_json().unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        call(
            &mut registry,
            json!({"protocolVersion":2,"documentId":"original","op":"stage_open","archive":cp}),
        );
        let rev = source.revision();
        let state = query(
            &mut registry,
            "original",
            rev,
            json!({"kind":"bind","definition":id(2),"object":id(3),"axis":"x"}),
        );
        assert_eq!(state["thickness_mm"], 240);
        assert_eq!(state["affected_instances"], json!([id(5), id(6)]));
        let binding = state["binding"].clone();
        let meta = json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z","name":"Wall family","meshes":[],"curves":[],"layers":[],"activeLayer":"Default",
            "blueprint":{"version":"1.0","name":"Wall family","description":"","nodes":[],"wires":[],"nativeWallControls":[binding]}});
        let dir = std::env::temp_dir().join(format!(
            "tomo-wall-control-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let path = dir.join("family.tomo");
        fs::write(&path,json!({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":rev,
            "kernelCheckpoint":archive(&mut registry,"original",rev),"projectMetadata":meta}).to_string()).unwrap();
        let store = NativeExactProjectFile::from_owned_directory(&dir, "family.tomo").unwrap();
        let mut owned = store
            .adopt_live_v2(
                &registry,
                "00000000-0000-4000-a000-000000000001",
                "original",
                rev,
            )
            .unwrap();
        store
            .save_ordinary(&mut registry, &mut owned, rev, &meta.to_string())
            .unwrap();
        let saved = NativeExactProjectArchive::decode(&fs::read(&path).unwrap()).unwrap();
        let persisted: Value = serde_json::from_str(saved.project_metadata_json()).unwrap();
        assert_eq!(
            persisted["blueprint"]["nativeWallControls"],
            json!([binding])
        );
        let mut cold = KernelDocumentRegistryV2::default();
        let mut owned = store.reopen(&mut cold, "cold").unwrap();
        let persisted_binding = persisted["blueprint"]["nativeWallControls"][0].clone();
        let read = json!({"kind":"read","binding":persisted_binding});
        assert_eq!(
            query(&mut cold, "cold", rev, read.clone())["thickness_mm"],
            240
        );
        let before = archive(&mut cold, "cold", rev);
        let candidate = query(
            &mut cold,
            "cold",
            rev,
            json!({"kind":"preview","binding":persisted_binding,"expected_instances":state["affected_instances"],"new_thickness_mm":200}),
        );
        assert_eq!(candidate["thickness_mm"], 200);
        assert_eq!(archive(&mut cold, "cold", rev), before);
        let applied = exec(
            &mut cold,
            "cold",
            rev,
            json!({"type":"document_edit","edit":{"kind":"block","edit":{
            "operation":"set_wall_thickness","binding":persisted_binding,"expected_instances":state["affected_instances"],"new_thickness_mm":200}}}),
        );
        assert_eq!(applied["revision"], rev + 1);
        assert_eq!(
            query(&mut cold, "cold", rev + 1, read.clone())["thickness_mm"],
            200
        );
        store
            .save_ordinary(&mut cold, &mut owned, rev + 1, &persisted.to_string())
            .unwrap();
        let written = NativeExactProjectArchive::decode(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written.revision(), rev + 1);
        assert_eq!(
            serde_json::from_str::<Value>(written.project_metadata_json()).unwrap(),
            persisted
        );
        let cp = written.checkpoint();
        let edited = KernelSessionV2::import_checkpoint_json("edited-read", cp).unwrap();
        let next = edited.document_graph().unwrap();
        assert_eq!(next.objects[1], original.objects[1]);
        assert_eq!(next.definitions, original.definitions);
        assert_eq!(next.instances, original.instances);
        assert_eq!(next.groups, original.groups);
        assert_eq!(edited.history_depths(), (source.history_depths().0 + 1, 0));
        let mut reopened = KernelDocumentRegistryV2::default();
        let _owned = store.reopen(&mut reopened, "reopened").unwrap();
        assert_eq!(
            query(&mut reopened, "reopened", rev + 1, read.clone())["thickness_mm"],
            200
        );
        exec(&mut reopened, "reopened", rev + 1, json!({"type":"undo"}));
        assert_eq!(
            query(&mut reopened, "reopened", rev + 2, read.clone())["thickness_mm"],
            240
        );
        exec(&mut reopened, "reopened", rev + 2, json!({"type":"redo"}));
        assert_eq!(
            query(&mut reopened, "reopened", rev + 3, read)["thickness_mm"],
            200
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
