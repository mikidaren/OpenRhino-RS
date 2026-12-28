//! One host-owned, bounded cold source. Reusing it avoids replaying the
//! isolated checkpoint history for every checked root; no native write lease
//! or live project is cached here. Keep the artifact pin check on every reuse.
use super::*;
use tomo_kernel_wasm::{
    persistence_limits::MAX_HISTORY_CHECKPOINT_BYTES,
    session_v2::native_review_pin::NativeAgentAppendSourceV2,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AppendArtifactPin {
    leaf: String,
    sha256: String,
}
impl AppendArtifactPin {
    pub(super) fn from_status(status: &Value) -> Result<Self, String> {
        Ok(Self {
            leaf: status["checkpoint_leaf"]
                .as_str()
                .ok_or("Isolated checkpoint unavailable")?
                .into(),
            sha256: status["checkpoint_sha256"]
                .as_str()
                .ok_or("Isolated checkpoint pin unavailable")?
                .into(),
        })
    }
    pub(super) fn verify(&self, root: &Path) -> Result<(), String> {
        let path = own_artifact_path(root, &self.leaf)?;
        verify_pin(&path, &self.sha256, MAX_HISTORY_CHECKPOINT_BYTES)
    }
    fn read(&self, root: &Path) -> Result<Vec<u8>, String> {
        own_artifact(root, &self.leaf, &self.sha256, MAX_HISTORY_CHECKPOINT_BYTES)
    }
}

/// One slot across the entire desktop host, not one large archive per run.
/// The source owns its strict validated native session; it is never serialized
/// or lent to the embedded agent. Evict before replacing to bound residency.
pub(super) struct CachedAppendSource {
    run_id: String,
    artifact: AppendArtifactPin,
    source: NativeAgentAppendSourceV2,
}
pub(super) fn retire(cache: &mut Option<CachedAppendSource>, run_id: &str) {
    if cache.as_ref().is_some_and(|c| c.run_id == run_id) {
        *cache = None;
    }
}
pub(super) fn retire_changed(cache: &mut Option<CachedAppendSource>, run_id: &str, status: &Value) {
    if cache.as_ref().is_some_and(|c| {
        c.run_id == run_id && AppendArtifactPin::from_status(status).as_ref() != Ok(&c.artifact)
    }) {
        *cache = None;
    }
}
pub(super) fn load<'a>(
    cache: &'a mut Option<CachedAppendSource>,
    run_id: &str,
    artifact: &AppendArtifactPin,
    root: &Path,
    scope: &AgentDocumentScope,
    kernel: &NativeKernelSessionV2,
) -> Result<&'a NativeAgentAppendSourceV2, String> {
    if cache
        .as_ref()
        .is_some_and(|c| c.run_id == run_id && &c.artifact == artifact)
    {
        // Stream the verified artifact on every hit. Never use file size or
        // mtime as a substitute for the content hash.
        if let Err(e) = artifact.verify(root) {
            *cache = None;
            return Err(e);
        }
    } else {
        *cache = None;
        let bytes = artifact.read(root)?;
        let archive =
            std::str::from_utf8(&bytes).map_err(|_| "Isolated checkpoint is not native JSON")?;
        let source = kernel.cold_tomoai_append_source(scope, archive)?;
        *cache = Some(CachedAppendSource {
            run_id: run_id.to_owned(),
            artifact: artifact.clone(),
            source,
        });
    }
    Ok(&cache
        .as_ref()
        .ok_or("Native append source unavailable")?
        .source)
}

#[cfg(test)]
#[test]
fn append_source_artifact_pin_rejects_content_change_and_path_escape() {
    let root = std::env::temp_dir().join(id("append-source-pin-test"));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let first = b"checkpoint bytes";
    let artifact = AppendArtifactPin {
        leaf: "isolated.json".into(),
        sha256: digest(first),
    };
    fs::write(root.join(&artifact.leaf), first).unwrap();
    artifact.verify(&root).unwrap();
    assert_eq!(artifact.read(&root).unwrap(), first);
    fs::write(root.join(&artifact.leaf), b"different bytes!").unwrap();
    assert!(artifact.verify(&root).is_err());
    assert!(AppendArtifactPin {
        leaf: "../isolated.json".into(),
        ..artifact
    }
    .verify(&root)
    .is_err());
}

#[cfg(test)]
#[test]
fn append_source_cache_reuses_review_source_and_evicts_tampered_or_changed_artifact() {
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        command::KernelEntityV2,
        primitives::create_box,
        session::KernelSessionV2,
        session_document::{
            DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2,
            DocumentLayerV2, DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2,
            DocumentOwnerV2,
        },
        BodyId, RigidPlacement,
    };
    let root = std::env::temp_dir().join(id("cached-source-test"));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let native = NativeKernelSessionV2::default();
    let opened: Value = serde_json::from_str(
        &native
            .dispatch(
                &json!({"protocolVersion":2,"op":"open","documentId":"cache-target"}).to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(opened["ok"], true);
    let scope = native
        .capture_tomoai_scope(AgentSource {
            document_id: "cache-target".into(),
            revision: 0,
            selection_ids: vec![],
            selection_version: None,
            plane_version: None,
        })
        .unwrap();
    let id = |n: u64| DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"));
    let bodies = ["first", "second"].map(|name| KernelEntityV2::Body {
        body: create_box(
            BodyId(name.into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            1.,
            2.,
            3.,
        )
        .unwrap(),
    });
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        materials: vec![],
        definitions: vec![],
        groups: vec![],
        instances: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1),
            name: "Layer".into(),
            parent: None,
            material: None,
            color: [20, 30, 40, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        objects: bodies
            .iter()
            .enumerate()
            .map(|(i, e)| DocumentObjectV2 {
                id: id(i as u64 + 10),
                name: format!("Root {i}"),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
            })
            .collect(),
    };
    let mut source = KernelSessionV2::new("cache-source").unwrap();
    source
        .import_document_atomic_at(0, graph, bodies.into())
        .unwrap();
    let archive = source.export_checkpoint_json().unwrap();
    let artifact = AppendArtifactPin {
        leaf: "original.json".into(),
        sha256: digest(archive.as_bytes()),
    };
    fs::write(root.join(&artifact.leaf), &archive).unwrap();
    let roots = |n| NativeAppendRootSelectionV2 {
        root_object_ids: vec![id(n)],
        root_instance_ids: vec![],
    };
    let mut cache = None;
    let cached = load(&mut cache, "run", &artifact, &root, &scope, &native).unwrap();
    let first = native
        .preview_tomoai_append_cached(&scope, "first-lease".into(), cached, Some(&roots(10)))
        .unwrap();
    assert_eq!(
        native.tomoai_append_viewport_preview(&first).unwrap()["addedRootObjectIds"],
        json!([id(10)])
    );
    native.cancel_tomoai_append(&first).unwrap();
    let cached = load(&mut cache, "run", &artifact, &root, &scope, &native).unwrap();
    let second = native
        .preview_tomoai_append_cached(&scope, "second-lease".into(), cached, Some(&roots(11)))
        .unwrap();
    assert_eq!(
        native.tomoai_append_viewport_preview(&second).unwrap()["addedRootObjectIds"],
        json!([id(11)])
    );
    assert!(native.commit_tomoai_append(&first).is_err());
    native.cancel_tomoai_append(&second).unwrap();
    // Same path, different bytes; cache hit must stream and reject, not serve
    // a stale validated session. No source archive or native write escapes.
    fs::write(root.join(&artifact.leaf), format!("{archive} ")).unwrap();
    assert!(load(&mut cache, "run", &artifact, &root, &scope, &native).is_err());
    assert!(cache.is_none());
    fs::write(root.join(&artifact.leaf), &archive).unwrap();
    load(&mut cache, "run", &artifact, &root, &scope, &native).unwrap();
    retire_changed(
        &mut cache,
        "run",
        &json!({"checkpoint_leaf":"changed.json","checkpoint_sha256":artifact.sha256}),
    );
    assert!(cache.is_none());
    load(&mut cache, "run", &artifact, &root, &scope, &native).unwrap();
    retire(&mut cache, "other");
    assert!(cache.is_some());
    retire(&mut cache, "run");
    assert!(cache.is_none());
    assert!(native.tomoai_scope_is_current(&scope));
}
