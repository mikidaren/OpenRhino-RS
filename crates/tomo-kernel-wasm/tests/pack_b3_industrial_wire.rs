//! Actual pinned native registry export, selected subset, prepared import and cold replay.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::io::Write;
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    session_document::*,
    BodyId, RigidPlacement,
};
struct Host {
    registry: KernelDocumentRegistryV2,
    trace: Option<std::fs::File>,
}
impl Host {
    fn new() -> Self {
        Self {
            registry: Default::default(),
            trace: std::env::var_os("TOMO_PACK_B3_TRACE")
                .map(|p| std::fs::File::create(p).unwrap()),
        }
    }
    fn rpc(&mut self, doc: &str, op: &str, rev: Option<u64>, fields: Value) -> Value {
        let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
        if let Some(r) = rev {
            q["expectedRevision"] = json!(r)
        }
        q.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let input = q.to_string();
        let start = std::time::Instant::now();
        let raw = run_session_command_v2(&mut self.registry, &input);
        if let Some(f) = &mut self.trace {
            writeln!(f,"{}",json!({"label":format!("{doc}:{op}"),"request":input,"reply":raw,"nativeMs":start.elapsed().as_secs_f64()*1000.})).unwrap();
        }
        let result: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(result["ok"], true, "{doc} {op}: {result}");
        result
    }
    fn checkpoint(&mut self, doc: &str, revision: u64) -> String {
        self.rpc(doc, "checkpoint", Some(revision), json!({}))["result"]["archive"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}
fn uuid(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-1234-4000-8000-{n:012x}"))
}
fn layer(n: u32, name: &str) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: uuid(n),
        name: name.into(),
        parent: None,
        material: None,
        color: [150, 170, 180, 0],
        plot_color: [0, 0, 0, 0],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn fixture() -> KernelCommandV2 {
    let mut geo = KernelSessionV2::new("b3-shapes").unwrap();
    for (key, x, width, height) in [("beam", 0., 2., 4.), ("wall", 8., 3., 2.)] {
        let mut f = Plane::xy();
        f.origin = Vec3::new(x, 0., 0.);
        geo.execute(KernelCommandV2::Box {
            id: BodyId(key.into()),
            placement: RigidPlacement::try_from(f).unwrap(),
            width,
            depth: 3.,
            height,
        })
        .unwrap();
    }
    let entities: Vec<KernelEntityV2> = geo.entities().map(|(_, e)| e.clone()).collect();
    let objects = entities
        .iter()
        .enumerate()
        .map(|(i, e)| DocumentObjectV2 {
            id: uuid(10 + i as u32),
            name: if e.id().0 == "beam" {
                "Beam A"
            } else {
                "Wall B"
            }
            .into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uuid(1 + i as u32),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
        })
        .collect();
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1, "Structure"), layer(2, "Envelope")],
        materials: vec![],
        definitions: vec![],
        instances: vec![],
        groups: vec![DocumentGroupV2 {
            id: uuid(20),
            name: "Building A".into(),
            members: vec![uuid(10), uuid(11)],
        }],
        objects,
    };
    KernelCommandV2::ImportExchangeDocument { graph, entities }
}
#[test]
fn four_standard_formats_export_selected_and_roundtrip_native() {
    let mut h = Host::new();
    h.rpc("building", "open", None, json!({}));
    h.rpc("building", "execute", Some(0), json!({"command":fixture()}));
    let before = h.checkpoint("building", 1);
    for format in ["3dm", "step", "ifc", "skp"] {
        for selected in [false, true] {
            let mut export = json!({"format":format,"unit":"m"});
            if selected {
                export["ids"] = json!(["beam"])
            }
            let result = h.rpc(
                "building",
                "export_exact",
                Some(1),
                json!({"export":export}),
            )["result"]
                .clone();
            assert_eq!(result["format"], format);
            assert!(
                result.get("omitted").is_none(),
                "{format} planar boxes must both be representable"
            );
            let b64 = result["bytesBase64"].as_str().unwrap();
            let bytes = STANDARD.decode(b64).unwrap();
            assert_eq!(bytes.len(), result["byteLength"].as_u64().unwrap() as usize);
            let dest = format!("{format}-{}", if selected { "one" } else { "all" });
            h.rpc(&dest, "open", None, json!({}));
            let command = if format == "3dm" {
                json!({"type":"import_3dm_document","bytes":bytes})
            } else {
                h.rpc(&dest,"export_exact",Some(0),json!({"export":{"format":"prepare_import","sourceFormat":format,"bytesBase64":b64}}))["result"]["command"].clone()
            };
            h.rpc(&dest, "execute", Some(0), json!({"command":command}));
            let q = h.rpc(&dest, "inspect_mass_properties", Some(1), json!({}))["result"]["report"]
                .clone();
            assert_eq!(
                q["leafCount"],
                if selected { 1 } else { 2 },
                "{format}: {q}"
            );
            let total = q["totals"]["volumeM3"]["value"]
                .as_f64()
                .expect("native solid volume");
            assert!(
                (total - if selected { 24. } else { 42. }).abs() < 1e-7,
                "{format} volume {total}"
            );
            let names: Vec<_> = q["rows"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|r| r["name"].as_str())
                .collect();
            assert!(names.contains(&"Beam A"), "{format} native name: {names:?}");
            assert_eq!(names.contains(&"Wall B"), !selected);
            let saved = h.checkpoint(&dest, 1);
            let cold = format!("{dest}-cold");
            h.rpc(&cold, "stage_open", None, json!({"archive":saved}));
            let cold_q = h.rpc(&cold, "inspect_mass_properties", Some(1), json!({}))["result"]
                ["report"]
                .clone();
            assert_eq!(cold_q, q);
            h.rpc(
                &dest,
                "execute",
                Some(1),
                json!({"command":{"type":"undo"}}),
            );
            h.rpc(
                &dest,
                "execute",
                Some(2),
                json!({"command":{"type":"redo"}}),
            );
            let redo = h.rpc(&dest, "inspect_mass_properties", Some(3), json!({}))["result"]
                ["report"]
                .clone();
            let mut expected_redo = q.clone();
            expected_redo["revision"] = json!(3);
            assert_eq!(redo, expected_redo);
            if selected {
                let command=h.rpc(&dest,"export_exact",Some(3),json!({"export":{"format":"prepare_import","sourceFormat":format,"bytesBase64":b64}}))["result"]["command"].clone();
                h.rpc(&dest, "execute", Some(3), json!({"command":command}));
                let twice = h.rpc(&dest, "inspect_mass_properties", Some(4), json!({}))["result"]
                    ["report"]
                    .clone();
                assert_eq!(twice["leafCount"], 2, "{format} repeated native import");
                assert!(
                    (twice["totals"]["volumeM3"]["value"].as_f64().unwrap() - 48.).abs() < 1e-7
                );
                let repeat = h.checkpoint(&dest, 4);
                let repeat_cold = format!("{dest}-repeat-cold");
                h.rpc(&repeat_cold, "stage_open", None, json!({"archive":repeat}));
                assert_eq!(
                    h.rpc(&repeat_cold, "inspect_mass_properties", Some(4), json!({}))["result"]
                        ["report"],
                    twice
                );
                h.rpc(
                    &dest,
                    "execute",
                    Some(4),
                    json!({"command":{"type":"undo"}}),
                );
                assert_eq!(
                    h.rpc(&dest, "inspect_mass_properties", Some(5), json!({}))["result"]["report"]
                        ["leafCount"],
                    1
                );
            }
        }
    }
    assert_eq!(h.checkpoint("building", 1), before);
}
