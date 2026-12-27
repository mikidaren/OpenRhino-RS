//! Independent architectural quantity fixture through the Tauri JSON host.
//! Set TOMO_PACK_B2_TRACE to replay the same inputs using the production WASM worker.
#[path = "../../../apps/desktop/src-tauri/src/kernel_session_v2_host.rs"]
mod native;
use native::NativeKernelSessionV2;
use serde_json::{json, Value};
use std::{io::Write, time::Instant};
use tomo_nurbs::brep::v2::{command::EntityIdV2, session::KernelSessionV2, Curve3D, Surface3D};

struct Witness {
    host: NativeKernelSessionV2,
    doc: &'static str,
    rev: u64,
    trace: Option<std::fs::File>,
}
impl Witness {
    fn new() -> Self {
        Self {
            host: Default::default(),
            doc: "b2-building",
            rev: 0,
            trace: std::env::var_os("TOMO_PACK_B2_TRACE")
                .map(|p| std::fs::File::create(p).unwrap()),
        }
    }
    fn rpc(&mut self, label: &str, op: &str, fields: Value) -> Value {
        let mut request = json!({"protocolVersion":2,"documentId":self.doc,"op":op});
        if !matches!(op, "open" | "stage_open") {
            request["expectedRevision"] = json!(self.rev);
        }
        request
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let request = request.to_string();
        let start = Instant::now();
        let raw = self.host.dispatch(&request).unwrap();
        if let Some(f) = &mut self.trace {
            writeln!(f,"{}",json!({"label":label,"request":request,"reply":raw,"nativeMs":start.elapsed().as_secs_f64()*1000.})).unwrap();
        }
        let result: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(result["ok"], true, "{label}: {result}");
        if op == "execute" {
            self.rev += 1;
        }
        assert_eq!(result["revision"], self.rev, "{label}");
        result["result"].clone()
    }
    fn exec(&mut self, command: Value) {
        self.rpc("fixture edit", "execute", json!({"command":command}));
    }
    fn doc(&mut self, kind: &str, edit: Value) {
        self.exec(json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}}));
    }
    fn report(&mut self, label: &str, targets: Value) -> Value {
        let result = self.rpc(
            label,
            "inspect_mass_properties",
            json!({"scope":{"targets":targets}}),
        );
        assert_eq!(result["report"]["schema"], "tomo.quantities/1");
        result["report"].clone()
    }
}
fn p(x: f64, y: f64, z: f64) -> Value {
    json!({"x":x,"y":y,"z":z})
}
fn id(i: u32) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}
fn stock(key: &str, x: f64, y: f64, z: f64, width: f64, depth: f64, height: f64) -> Value {
    json!({"type":"box","id":key,"placement":{"origin":p(x,y,z),"x_axis":p(1.,0.,0.),"y_axis":p(0.,1.,0.),"normal":p(0.,0.,1.)},"width":width,"depth":depth,"height":height})
}
fn layer(n: u32, name: &str, parent: Value) -> Value {
    json!({"id":id(n),"name":name,"parent":parent,"material":null,"color":[36,109,185,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}
fn material(n: u32, name: &str) -> Value {
    json!({"id":id(n),"name":name,"plugin_id":null,"ambient":[0,0,0,0],"diffuse":[89,33,22,0],"emission":[0,0,0,0],"specular":[0,0,0,0],"reflection":[0,0,0,0],"transparent":[0,0,0,0],"ior":1.5,"reflectivity":0.0,"shine":0.0,"transparency":0.0,"shareable":true,"disable_lighting":false,"fresnel":false,"reflection_glossiness":0.0,"refraction_glossiness":0.0,"fresnel_ior":1.5,"render_material_id":null,"use_texture_alpha":false})
}
fn near(v: &Value, k: &str, expected: f64) {
    let actual = v["metrics"][k]["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{k} not numeric: {}", v["metrics"][k]));
    assert!(
        (actual - expected).abs() < 1e-8,
        "{k}: {actual} != {expected}: {v}"
    );
}
fn row<'a>(report: &'a Value, key: &str) -> &'a Value {
    report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["entityId"] == key)
        .unwrap_or_else(|| panic!("Missing {key}: {report}"))
}
fn assert_box(report: &Value, key: &str, volume: f64, area: f64) {
    let r = row(report, key);
    near(r, "volumeM3", volume);
    near(r, "areaM2", area);
}
#[test]
fn architectural_mixed_quantities_and_history() {
    let mut w = Witness::new();
    w.rpc("open", "open", json!({}));
    w.doc("initialize", layer(1, "结构, \"砼\"", Value::Null));
    w.doc(
        "layer",
        json!([{"kind":"create","layer":layer(2,"Reference",json!(id(1)))}]),
    );
    w.doc("create_material", material(10, "混凝土, \"A\""));
    w.doc(
        "layer",
        json!([{"kind":"set_material","id":id(1),"material":id(10)}]),
    );
    for (n, l, geometry) in [
        (3, 1, stock("loose-box", 0., 0., 0., 2., 3., 4.)),
        (4, 1, stock("prototype", -4., 0., 0., 1., 2., 3.)),
        (
            5,
            2,
            json!({"type":"line","id":"space-line","start":p(4.,0.,0.),"end":p(4.,3.,4.)}),
        ),
        (
            6,
            2,
            json!({"type":"point","id":"datum","point":p(5.,1.,0.)}),
        ),
    ] {
        w.doc(
            "create_on_layer",
            json!({"object_id":id(n),"layer":id(l),"geometry":geometry}),
        );
    }
    let instance = |n: u32, dx: f64, scale: f64| {
        let transform = [
            [scale, 0., 0., dx],
            [0., scale, 0., 0.],
            [0., 0., scale, 0.],
            [0., 0., 0., 1.],
        ];
        json!({"id":id(n),"name":format!("Unit {n}"),"owner":{"kind":"model"},"mode":"normal","definition":id(7),"layer":id(1),"material":null,"material_source":"layer","native_transform":transform,"metre_transform":transform})
    };
    w.doc("block",json!({"operation":"define_with_initial_instance","definition":{"id":id(7),"name":"Bay, \"A\"","description":"","url":"","url_tag":"","units":0,"metres_per_unit":1.,"custom_unit_name":"","members":[id(4)]},"model_objects":[id(4)],"instance":instance(8,0.,1.)}));
    w.exec(json!({"type":"transform_batch","targets":[{"kind":"instance","id":id(8)}],"transform":{"kind":"scale","world_pivot":p(-2.,0.,0.),"factors":p(2.,2.,2.)}}));
    w.doc(
        "block",
        json!({"operation":"insert","instance":instance(9,20.,1.)}),
    );
    w.doc(
        "group",
        json!({"op":"group","id":id(11),"name":"Survey refs","members":[id(5),id(6)]}),
    );
    let archive = w.rpc("UI checkpoint", "checkpoint", json!({}))["archive"].clone();
    let loose = json!({"kind":"body","id":"loose-box"});
    let linked = json!({"kind":"instance","id":id(8)});
    let refs = json!({"kind":"group","id":id(11)});
    let targets = json!([loose, linked, refs]);
    let mixed = w.report("mixed selected report", targets.clone());
    assert_box(
        &mixed,
        "loose-box",
        2. * 3. * 4.,
        2. * (2. * 3. + 3. * 4. + 2. * 4.),
    );
    assert_box(
        &mixed,
        "prototype",
        2. * 4. * 6.,
        2. * (2. * 4. + 4. * 6. + 2. * 6.),
    );
    let prototype = row(&mixed, "prototype");
    assert_eq!(prototype["instancePath"], json!([id(8)]));
    assert_eq!(prototype["definition"]["id"], id(7));
    assert_eq!(row(&mixed, "loose-box")["layer"]["name"], "结构, \"砼\"");
    assert_eq!(
        row(&mixed, "loose-box")["material"]["name"],
        "混凝土, \"A\""
    );
    near(row(&mixed, "space-line"), "lengthM", 3_f64.hypot(4.));
    assert!(mixed["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["instancePath"] != json!([id(9)])));
    assert!(row(&mixed, "datum")["metrics"]["volumeM3"]["value"].is_null());
    assert_eq!(mixed["totals"]["volumeM3"]["value"], 72.);
    assert_eq!(mixed["totals"]["areaM2"]["value"], 140.);
    assert_eq!(mixed["totals"]["lengthM"]["value"], 5.);
    // Pick original native topology IDs from authenticated checkpoint, never display triangles.
    let checkpoint =
        KernelSessionV2::import_checkpoint_json("b2 topology", archive.as_str().unwrap()).unwrap();
    let body = checkpoint
        .entity(&EntityIdV2("loose-box".into()))
        .unwrap()
        .body()
        .unwrap();
    let face=body.faces.iter().find(|f|matches!(&f.surface,Surface3D::Plane{frame} if frame.normal.z.abs()>0.999 && (frame.origin.z-4.).abs()<1e-9)).unwrap();
    let edge = body
        .edges
        .iter()
        .find(
            |e| matches!(&e.curve,Curve3D::Line{start,end} if (end.distance(*start)-2.).abs()<1e-9),
        )
        .unwrap();
    let face_report = w.report(
        "native top face",
        json!([{"kind":"face","bodyId":"loose-box","id":face.id.0}]),
    );
    let face_row = &face_report["rows"][0];
    near(face_row, "areaM2", 2. * 3.);
    near(face_row, "perimeterM", 2. * (2. + 3.));
    let edge_report = w.report(
        "native 2m edge",
        json!([{"kind":"edge","bodyId":"loose-box","id":edge.id.0}]),
    );
    near(&edge_report["rows"][0], "lengthM", 2.);
    let d = w.rpc(
        "3-4-5 distance",
        "inspect_mass_properties",
        json!({"measurement":{"kind":"distance","start":p(4.,0.,0.),"end":p(4.,3.,4.)}}),
    );
    assert_eq!(d["measurement"]["metres"], 5.);
    let a=w.rpc("orthogonal angle","inspect_mass_properties",json!({"measurement":{"kind":"angle","from1":p(0.,0.,0.),"to1":p(2.,0.,0.),"from2":p(0.,0.,0.),"to2":p(0.,0.,4.)}}));
    assert_eq!(a["measurement"]["degrees"], 90.);
    assert_eq!(
        w.rpc("read-only quantities", "checkpoint", json!({}))["archive"],
        archive
    );
    w.exec(json!({"type":"transform_batch","targets":[{"kind":"entity","id":"loose-box"}],"transform":{"kind":"scale","world_pivot":p(0.,0.,0.),"factors":p(2.,2.,2.)}}));
    let after = w.report("mixed after scale", targets.clone());
    assert_box(
        &after,
        "loose-box",
        4. * 6. * 8.,
        2. * (4. * 6. + 6. * 8. + 4. * 8.),
    );
    assert_box(&after, "prototype", 48., 88.);
    w.exec(json!({"type":"undo"}));
    let undone = w.report("mixed after undo", targets.clone());
    assert_eq!(undone["rows"], mixed["rows"]);
    w.exec(json!({"type":"redo"}));
    let redone = w.report("mixed after redo", targets.clone());
    assert_eq!(redone["rows"], after["rows"]);
    let saved = w.rpc("edited checkpoint", "checkpoint", json!({}))["archive"].clone();
    w.doc = "b2-cold";
    w.rpc("cold reopen", "stage_open", json!({"archive":saved}));
    let cold = w.report("mixed after cold open", targets);
    assert_eq!(cold["rows"], after["rows"]);
}
