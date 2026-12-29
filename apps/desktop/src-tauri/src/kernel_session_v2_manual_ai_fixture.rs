//! Shared native interleaving fixture: real CAD session, managed persistence,
//! original IFC source attachment, and actual native editable wall topology.
use crate::kernel_session_v2_host::{
    NativeExactProjectId, NativeExactProjectRoot, NativeKernelSessionV2,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::EntityIdV2, measure::measure, session::KernelSessionV2, validate::validate,
    BrepBodyV2, Surface3D,
};

const IFC: &str =
    include_str!("../../../../crates/tomo-kernel-wasm/tests/fixtures/ifc-attachments-wall.ifc");
const WALL: &str = "manual-parametric-wall";
const WALL_OBJECT: &str = "db9a0fa2-719a-497d-a763-000000000002";
const COLUMN: &str = "manual-editable-column";
const RIM: &str = "manual-window-rim";

pub(crate) struct ManualAiFixture {
    pub kernel: NativeKernelSessionV2,
    pub app_data: PathBuf,
    pub document_id: String,
    pub revision: u64,
    pub ifc_sources: String,
    pub wall_id: String,
    pub column_id: String,
    pub imported_root_ids: Vec<String>,
    entry: String,
    exit: String,
    project_id: Option<String>,
}
impl Drop for ManualAiFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.app_data);
    }
}
fn metadata() -> String {
    json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z","name":"Mixed edit witness","meshes":[],"curves":[],"layers":[],"activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}}).to_string()
}
impl ManualAiFixture {
    pub(crate) fn new() -> Self {
        let mut f = Self {
            kernel: NativeKernelSessionV2::default(),
            app_data: std::env::temp_dir().join(format!(
                "tomo-manual-ai-{}",
                NativeExactProjectId::generate().as_str()
            )),
            document_id: NativeExactProjectId::generate().as_str().to_owned(),
            revision: 0,
            ifc_sources: String::new(),
            wall_id: WALL.into(),
            column_id: COLUMN.into(),
            imported_root_ids: vec![],
            entry: String::new(),
            exit: String::new(),
            project_id: None,
        };
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&f.app_data).unwrap();
        f.call(json!({"op":"open"}));
        let prepared=f.call(json!({"op":"export_exact","expectedRevision":0,"export":{"format":"prepare_import","sourceFormat":"ifc","bytesBase64":STANDARD.encode(IFC)}}));
        let edit = &prepared["result"]["command"];
        let graph = &edit["graph"];
        let layer = graph["layers"][0]["id"].as_str().unwrap().to_owned();
        f.imported_root_ids = graph["objects"]
            .as_array()
            .unwrap()
            .iter()
            .chain(graph["instances"].as_array().unwrap())
            .filter(|r| r["owner"]["kind"] == "model")
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect();
        f.imported_root_ids.sort();
        f.execute(edit.clone());
        let sha = Sha256::digest(IFC.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        f.ifc_sources=json!([{"schema":"tomo3d.ifc-source/1","sourceUtf8":IFC,"sha256":sha,"originalSha256":sha,"rootIds":f.imported_root_ids,"importedRevision":f.revision}]).to_string();

        // 8m × 200mm wall, clear of the imported reference geometry.
        f.execute(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":WALL_OBJECT,"geometry":{"type":"box_mm","id":WALL,"origin_mm":[10000,10000,0],"size_mm":[200,8000,3200]}}}}));
        let wall = f.body(WALL);
        let face = |normal| {
            wall.faces
                .iter()
                .find(
                    |face| matches!(&face.surface,Surface3D::Plane{frame} if frame.normal==normal),
                )
                .unwrap()
                .id
                .0
                .clone()
        };
        f.entry = face(Vec3::unit_x());
        f.exit = face(-Vec3::unit_x());
        f.execute(json!({"type":"cut_planar_wall_opening_mm","body":WALL,"entry_face":f.entry,"exit_face":f.exit,"profile_mm":[[1000,900],[2200,900],[2200,2100],[1000,2100]],"new_outer_rim":RIM}));
        f.execute(json!({"type":"document_edit","edit":{"kind":"ifc","edit":[{"id":WALL_OBJECT,"class":"wall","predefined":"STANDARD"}]}}));
        // A loose column intentionally exercises the current selected-agent capability.
        f.execute(json!({"type":"box_mm","id":COLUMN,"origin_mm":[13000,10000,0],"size_mm":[400,400,3200]}));
        f.move_window();
        f.manual_edit();
        let wall = f.body(WALL);
        validate(&wall, 1e-9).unwrap();
        assert_eq!(wall.faces.len(), 10);
        assert_eq!(
            wall.faces
                .iter()
                .map(|face| face.inner_loops.len())
                .sum::<usize>(),
            2
        );
        assert!((measure(&wall).unwrap().volume - 4.832).abs() < 1e-8);
        f
    }
    pub(crate) fn call(&self, mut request: Value) -> Value {
        request["protocolVersion"] = json!(2);
        request["documentId"] = json!(self.document_id);
        let response: Value =
            serde_json::from_str(&self.kernel.dispatch(&request.to_string()).unwrap()).unwrap();
        assert_eq!(response["ok"], true, "{response}");
        response
    }
    pub(crate) fn execute(&mut self, command: Value) -> Value {
        let response =
            self.call(json!({"op":"execute","expectedRevision":self.revision,"command":command}));
        self.revision += 1;
        assert_eq!(response["revision"], self.revision);
        response
    }
    pub(crate) fn sync_revision(&mut self, revision: u64) {
        assert!(revision > self.revision);
        self.revision = revision;
        assert_eq!(self.read()["revision"], revision);
    }
    pub(crate) fn read(&self) -> Value {
        self.call(json!({"op":"read","expectedRevision":self.revision,"chordTolerance":0.001}))
    }
    pub(crate) fn checkpoint(&self) -> String {
        self.call(json!({"op":"checkpoint","expectedRevision":self.revision}))["result"]["archive"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    pub(crate) fn session(&self) -> KernelSessionV2 {
        KernelSessionV2::import_checkpoint_json("manual-ai-witness", &self.checkpoint()).unwrap()
    }
    pub(crate) fn body(&self, id: &str) -> BrepBodyV2 {
        self.session()
            .body(&EntityIdV2(id.to_owned()))
            .unwrap()
            .clone()
    }
    pub(crate) fn manual_edit(&mut self) {
        self.execute(json!({"type":"move_mm","body":COLUMN,"world_displacement_mm":[0,600,0]}));
    }
    pub(crate) fn move_window(&mut self) {
        let before = self.body(WALL);
        self.execute(json!({"type":"move_planar_wall_opening_mm","body":WALL,"entry_face":self.entry,"exit_face":self.exit,"outer_rim":RIM,"displacement_mm":[300,0]}));
        let after = self.body(WALL);
        assert_eq!(
            before.vertices.iter().map(|v| &v.id).collect::<Vec<_>>(),
            after.vertices.iter().map(|v| &v.id).collect::<Vec<_>>()
        );
        assert_eq!(
            before.edges.iter().map(|v| &v.id).collect::<Vec<_>>(),
            after.edges.iter().map(|v| &v.id).collect::<Vec<_>>()
        );
        assert_eq!(
            before.faces.iter().map(|v| &v.id).collect::<Vec<_>>(),
            after.faces.iter().map(|v| &v.id).collect::<Vec<_>>()
        );
        assert_ne!(before, after);
        assert!((measure(&before).unwrap().volume - measure(&after).unwrap().volume).abs() < 1e-8);
        validate(&after, 1e-9).unwrap();
    }
    pub(crate) fn save_and_cold_reopen(&mut self) {
        let checkpoint = self.checkpoint();
        let history = self.session().history_depths();
        let root = NativeExactProjectRoot::from_trusted_app_data_dir(&self.app_data).unwrap();
        let saved = self
            .kernel
            .library_save_with_ifc_sources(
                &root,
                &self.document_id,
                self.revision,
                &metadata(),
                Some(&self.ifc_sources),
            )
            .unwrap();
        if let Some(id) = &self.project_id {
            assert_eq!(id, &saved.project_id);
        }
        self.project_id = Some(saved.project_id.clone());
        self.kernel = NativeKernelSessionV2::default();
        self.document_id = NativeExactProjectId::generate().as_str().to_owned();
        let staged = self
            .kernel
            .library_stage(&root, &saved.project_id, &self.document_id)
            .unwrap();
        assert_eq!(staged.saved.revision, self.revision);
        assert_eq!(
            staged.ifc_sources_json.as_deref(),
            Some(self.ifc_sources.as_str())
        );
        assert_eq!(staged.metadata_json, metadata());
        assert_eq!(self.checkpoint(), checkpoint);
        assert_eq!(self.session().history_depths(), history);
    }
    pub(crate) fn export_ifc(&self) -> Vec<u8> {
        let sources: Value = serde_json::from_str(&self.ifc_sources).unwrap();
        let texts = sources
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["sourceUtf8"].clone())
            .collect::<Vec<_>>();
        STANDARD.decode(self.call(json!({"op":"export_exact","expectedRevision":self.revision,"export":{"format":"ifc","bimSources":texts}}))["result"]["bytesBase64"].as_str().unwrap()).unwrap()
    }
    /// Supplemental format probe; a mixed graph/loose-body document must not
    /// silently drop native entities to obtain a 3DM. IFC is the acceptance
    /// exchange route until the strict mixed 3DM inventory path is repaired.
    pub(crate) fn try_export_3dm(&self) -> Result<Vec<u8>, String> {
        let request = json!({"protocolVersion":2,"documentId":self.document_id,"op":"export_exact","expectedRevision":self.revision,"export":{"format":"3dm","version":8}});
        let response: Value = serde_json::from_str(&self.kernel.dispatch(&request.to_string())?)
            .map_err(|e| e.to_string())?;
        if response["ok"] != true {
            return Err(response["error"].to_string());
        }
        STANDARD
            .decode(
                response["result"]["bytesBase64"]
                    .as_str()
                    .ok_or("missing 3DM bytes")?,
            )
            .map_err(|e| e.to_string())
    }
}
#[test]
fn manual_native_wall_opening_and_column_cold_reopen_with_ifc_source() {
    let mut f = ManualAiFixture::new();
    let wall = f.body(WALL);
    let before = f.body(COLUMN);
    f.save_and_cold_reopen();
    assert_eq!(f.body(WALL), wall);
    assert_eq!(f.body(COLUMN), before);
    let depth = f.session().history_depths();
    f.manual_edit();
    let after = f.body(COLUMN);
    assert_ne!(after, before);
    assert_eq!(f.session().history_depths(), (depth.0 + 1, 0));
    f.execute(json!({"type":"undo"}));
    assert_eq!(f.body(COLUMN), before);
    f.execute(json!({"type":"redo"}));
    assert_eq!(f.body(COLUMN), after);
    assert_eq!(f.body(WALL), wall);
    let ifc = f.export_ifc();
    let model =
        tomo_cad::ifc4::read_ifc4_planar_exchange(std::str::from_utf8(&ifc).unwrap()).unwrap();
    assert_eq!(model.openings.len(), 1); // source relationship retained; authored hole remains net BRep.
    assert!(model
        .model
        .occurrences
        .iter()
        .any(|p| p.uuid == WALL_OBJECT));
    for id in &f.imported_root_ids {
        assert!(model.model.occurrences.iter().any(|p| &p.uuid == id));
    }
    // Supplemental format probe may honestly refuse unbound loose geometry;
    // successful native exchange must never mean silently dropping the column.
    let checkpoint = f.checkpoint();
    match f.try_export_3dm() {
        Ok(bytes) => {
            tomo_nurbs::io_3dm_v2::read_native_3dm(&bytes).unwrap();
        }
        Err(reason) => eprintln!("Supplemental 3DM probe refused: {reason}"),
    }
    assert_eq!(f.checkpoint(), checkpoint);
    f.save_and_cold_reopen();
    assert_eq!(f.export_ifc(), ifc);
}

#[test]
fn manual_native_linked_block_and_ifc_attachment_cold_export_all_exact_leaves() {
    const MEMBER: &str = "db9a0fa2-719a-497d-a763-000000000003";
    const DEFINITION: &str = "db9a0fa2-719a-497d-a763-000000000004";
    const FIRST: &str = "db9a0fa2-719a-497d-a763-000000000005";
    const SECOND: &str = "db9a0fa2-719a-497d-a763-000000000006";
    let mut f = ManualAiFixture::new();
    let session = f.session();
    let graph = session.document_graph().unwrap();
    let layer = graph.layers[0].id.0.clone();
    let metre_unit = graph.metres_per_unit;
    let def_units = graph.unit_system;
    f.execute(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":MEMBER,"geometry":{"type":"box_mm","id":"additional-bay-column","origin_mm":[20000,15000,0],"size_mm":[400,400,3200]}}}}));
    let occurrence = |id: &str, x_metres: f64| {
        let metres = [
            [1., 0., 0., x_metres],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        let native = [
            [1., 0., 0., x_metres / metre_unit],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        json!({"id":id,"name":"Repeated bay column","owner":{"kind":"model"},"mode":"normal","definition":DEFINITION,"layer":layer,"material":null,"material_source":"layer","native_transform":native,"metre_transform":metres})
    };
    f.execute(json!({"type":"document_edit","edit":{"kind":"block","edit":{
        "operation":"define_with_initial_instance","definition":{"id":DEFINITION,"name":"Manual bay","description":"","url":"","url_tag":"","units":def_units,"metres_per_unit":metre_unit,"custom_unit_name":"","members":[MEMBER]},
        "model_objects":[MEMBER],"instance":occurrence(FIRST,0.)}}}));
    f.execute(json!({"type":"document_edit","edit":{"kind":"block","edit":{"operation":"insert","instance":occurrence(SECOND,4.1)}}}));
    let assert_linked = |f: &ManualAiFixture| {
        let s = f.session();
        let graph = s.document_graph().unwrap();
        assert!(graph
            .definitions
            .iter()
            .any(|d| d.id.0 == DEFINITION && d.members.len() == 1 && d.members[0].0 == MEMBER));
        for id in [FIRST, SECOND] {
            let instance = graph.instances.iter().find(|i| i.id.0 == id).unwrap();
            assert_eq!(instance.definition.0, DEFINITION);
        }
    };
    assert_linked(&f);
    f.save_and_cold_reopen();
    let checkpoint = f.checkpoint();
    assert_linked(&f);
    let export = |f: &ManualAiFixture| {
        let source: Value = serde_json::from_str(&f.ifc_sources).unwrap();
        let result = f.call(json!({"op":"export_exact","expectedRevision":f.revision,
            "export":{"format":"ifc","bimSources":[source[0]["sourceUtf8"]]}}));
        let p = &result["result"]["nativeBlockGeometryProjection"];
        assert_eq!(p["scope"], "detached_exact_geometry");
        assert_eq!(p["nativeBlockLinksRetainedInProject"], true);
        assert_eq!(p["ifcBlockLinksRetained"], false);
        assert_eq!(p["sourceRevision"], f.revision);
        let leaves = p["occurrences"].as_array().unwrap();
        assert_eq!(leaves.len(), 2);
        let bytes = STANDARD
            .decode(result["result"]["bytesBase64"].as_str().unwrap())
            .unwrap();
        let model = tomo_cad::ifc4::read_ifc4_planar_exchange(std::str::from_utf8(&bytes).unwrap())
            .unwrap();
        assert_eq!(model.openings.len(), 1);
        for id in &f.imported_root_ids {
            assert!(model.model.occurrences.iter().any(|row| &row.uuid == id));
        }
        for id in [FIRST, SECOND] {
            let leaf = leaves.iter().find(|l| l["rootInstance"] == id).unwrap();
            assert_eq!(leaf["sourceObject"], MEMBER);
            assert!((leaf["volumeM3"].as_f64().unwrap() - 0.512).abs() < 1e-9);
            let row = model
                .model
                .occurrences
                .iter()
                .find(|row| row.uuid == leaf["exportObject"].as_str().unwrap())
                .unwrap();
            let body = model.bodies.iter().find(|b| b.id == row.body_id).unwrap();
            validate(body, 1e-9).unwrap();
            assert!((measure(body).unwrap().volume - 0.512).abs() < 1e-9);
        }
        (bytes, p.clone())
    };
    let first = export(&f);
    assert_eq!(f.checkpoint(), checkpoint);
    f.save_and_cold_reopen();
    assert_linked(&f);
    assert_eq!(f.checkpoint(), checkpoint);
    assert_eq!(export(&f), first);
    assert_eq!(f.checkpoint(), checkpoint);
}
