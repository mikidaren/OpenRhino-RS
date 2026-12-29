use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};
use tomo_nurbs::brep::v2::{
    measure::measure,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, RigidPlacement, ShellKind,
};

const LAYER: &str = "6ca698a8-2ef3-4a4e-88a1-11d62a689661";
const OBJECT: &str = "6ca698a8-2ef3-4a4e-88a1-11d62a689662";
const TOL: f64 = 1e-9;

fn graph(source: Value, cap: Option<bool>, direction: Vec3) -> Value {
    let mut params = json!({"direction":{"kind":"Vec3","value":direction}});
    if let Some(cap) = cap { params["cap"] = json!({"kind":"Bool","value":cap}); }
    json!({
        "version":"1","name":"Exact extrusion and Cap","description":"",
        "nodes":[{"id":"source","kind":source["kind"],"position":[0,0],"params":source["params"]},
            {"id":"walls","kind":"solid.extrude","position":[250,0],"params":params},
            {"id":"cap","kind":"solid.cap_holes","position":[500,0],"params":{}}],
        "wires":[{"id":"source-wall","from_node":"source","from_pin":"curve","to_node":"walls","to_pin":"curve"},
            {"id":"wall-cap","from_node":"walls","from_pin":"geometry","to_node":"cap","to_pin":"geometry"}]
    })
}

fn pins(walls: bool) -> Value {
    if walls {
        json!([{"node":"walls","port":"geometry","body":"wall-body"},
               {"node":"cap","port":"geometry","body":"cap-body"}])
    } else {
        json!([{"node":"cap","port":"geometry","body":"cap-body"}])
    }
}

fn rpc(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut r = json!({"protocolVersion":2,"documentId":doc,"op":op});
    r.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let reply: Value = serde_json::from_str(&run_session_command_v2(host, &r.to_string())).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

fn preview(graph: &Value, outputs: &Value) -> Value {
    let q = json!({"graph":graph,"outputs":outputs,"chordTolerance":0.001});
    let answer: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(answer["diagnostics"].is_null(), "{answer}");
    for view in answer["views"].as_array().unwrap() {
        assert_eq!(view["display"]["status"], "ready", "{answer}");
    }
    answer["views"].clone()
}

fn read(host: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    rpc(host, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
}

fn checkpoint(host: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    rpc(host, doc, "checkpoint", json!({"expectedRevision":rev}))["result"]["archive"]
        .as_str().unwrap().to_owned()
}

fn execute(host: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    rpc(host, doc, "execute", json!({"expectedRevision":rev,"command":command}))
}

fn body(archive: &str, id: &str) -> BrepBodyV2 {
    let cp: Value = serde_json::from_str(archive).unwrap();
    cp["current"].as_array().unwrap().iter()
        .filter_map(|slot| cp["snapshots"][slot.as_u64().unwrap() as usize]["archive"].as_str())
        .map(|raw| serde_json::from_str::<BrepBodyV2>(raw).unwrap())
        .find(|b| b.id.0 == id).unwrap()
}

fn rectangle(center: Vec3) -> Value {
    json!({"kind":"curve.rectangle","params":{"width":{"kind":"Float","value":5.},
        "depth":{"kind":"Float","value":7.},"center":{"kind":"Vec3","value":center}}})
}

fn near(a: f64, b: f64) {
    assert!((a-b).abs() < 1e-8, "{a} != {b}");
}

fn world_outline(body: &BrepBodyV2, base: &[Vec3], delta: Vec3) {
    assert_eq!(body.vertices.len(), 2 * base.len());
    for expected in base.iter().copied().chain(base.iter().map(|p| *p+delta)) {
        assert!(body.vertices.iter().any(|v| body.placement.world_point(v.position).unwrap()
            .distance(expected) <= TOL), "unrepresented corner {expected:?}");
    }
}

fn check_chain(g: &Value, base: &[Vec3], direction: Vec3, expected_volume: f64) {
    let outputs = pins(true);
    let mut host = KernelDocumentRegistryV2::default();
    rpc(&mut host, "source", "open", json!({}));
    let blank = checkpoint(&mut host, "source", 0);
    let draft = preview(g, &outputs);
    assert_eq!(draft.as_array().unwrap().len(), 2);
    assert_eq!(checkpoint(&mut host, "source", 0), blank);
    let baked = rpc(&mut host, "source", "bake_blueprint_exact",
        json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":outputs}}));
    assert_eq!(baked["revision"], 1);
    let readback = read(&mut host, "source", 1);
    assert_eq!(readback["undoDepth"], 1);
    for staged in draft.as_array().unwrap() {
        let committed = readback["views"].as_array().unwrap().iter()
            .find(|v| v["entityId"] == staged["entityId"]).unwrap();
        assert_eq!(staged["display"], committed["display"]);
    }
    let cp = checkpoint(&mut host, "source", 1);
    let (wall, cap) = (body(&cp, "wall-body"), body(&cp, "cap-body"));
    assert_eq!(wall.shells.len(), 1);
    assert_eq!(wall.shells[0].kind, ShellKind::Open);
    assert_eq!((wall.faces.len(), wall.coedges.iter().filter(|c| c.twin.is_none()).count()), (4, 8));
    assert_eq!(cap.shells.len(), 1);
    assert_eq!(cap.shells[0].kind, ShellKind::Outer);
    assert_eq!(cap.faces.len(), 6);
    assert!(cap.coedges.iter().all(|c| c.twin.is_some()));
    assert_eq!(wall.vertices, cap.vertices);
    assert_eq!(wall.edges, cap.edges);
    assert_eq!(wall.placement, cap.placement);
    world_outline(&cap, base, direction);
    near(measure(&cap).unwrap().volume, expected_volume);
    rpc(&mut host, "cap-only", "open", json!({}));
    assert_eq!(rpc(&mut host, "cap-only", "bake_blueprint_exact",
        json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":pins(false)}}))["revision"], 1);
    let only = read(&mut host,"cap-only",1);
    assert_eq!(only["views"].as_array().unwrap().len(),1);
    assert_eq!(only["undoDepth"],1);
    assert_eq!(body(&checkpoint(&mut host,"cap-only",1),"cap-body"), cap);
    rpc(&mut host, "cold", "stage_open", json!({"archive":cp}));
    assert_eq!(read(&mut host,"cold",1)["views"], readback["views"]);
    assert_eq!(execute(&mut host,"cold",1,json!({"type":"undo"}))["revision"], 2);
    assert_eq!(read(&mut host,"cold",2)["views"], json!([]));
    assert_eq!(execute(&mut host,"cold",2,json!({"type":"redo"}))["revision"], 3);
    assert_eq!(read(&mut host,"cold",3)["views"], readback["views"]);
}

#[test]
fn open_rectangle_and_separate_cap_keep_exact_rims_and_signed_tilted_chart() {
    let frame = Plane {
        origin: Vec3::new(100005.123456789,-6.512345678,5.252345678),
        x_axis: Vec3::new(0.6,0.,0.8), y_axis: Vec3::unit_y(), normal: Vec3::new(-0.8,0.,0.6),
    };
    let source = json!({"kind":"curve.rectangle_plane","params":{
        "plane":{"kind":"Plane","value":frame},
        "width":{"kind":"Float","value":5.},"depth":{"kind":"Float","value":7.}
    }});
    let base = [[-2.5,-3.5],[2.5,-3.5],[2.5,3.5],[-2.5,3.5]]
        .map(|[x,y]| frame.point_at(x,y));
    let delta = Vec3::new(-1.5,0.5,-4.25);
    let mut authored = graph(source, Some(false), delta);
    check_chain(&authored, &base, delta, 47.25);
    authored["nodes"][0]["params"]["plane"] = json!({"kind":"Plane","value":Plane::xy()});
    authored["nodes"].as_array_mut().unwrap().push(json!({
        "id":"plane","kind":"input.plane","position":[0,100],"params":{
            "origin":{"kind":"Vec3","value":frame.origin},
            "normal":{"kind":"Vec3","value":frame.normal}
        }
    }));
    authored["wires"].as_array_mut().unwrap().push(json!({
        "id":"plane-profile","from_node":"plane","from_pin":"plane","to_node":"source","to_pin":"plane"
    }));
    check_chain(&authored, &base, delta, 47.25);
}

#[test]
fn open_nonorthogonal_planar_outline_is_not_flattened_or_replaced_by_a_rectangle() {
    let origin = Vec3::new(100005.123456789,-6.512345678,5.252345678);
    let (x,y) = (Vec3::new(3.,2.,4.), Vec3::new(1.,7.,0.));
    let base = [origin,origin+x,origin+x+y,origin+y];
    let source = json!({"kind":"curve.polyline","params":{
        "closed":{"kind":"Bool","value":true},
        "points_json":{"kind":"String","value":serde_json::to_string(&base).unwrap()}
    }});
    let delta = Vec3::new(1.5,-0.5,4.25);
    check_chain(&graph(source, Some(false), delta), &base, delta, 36.75);
}

#[test]
fn cap_on_already_closed_legacy_extrude_preserves_exact_old_body_in_one_layered_bake() {
    let center = Vec3::new(5.,-4.,2.);
    let delta = Vec3::new(-1.5,0.5,-4.25);
    let g = graph(rectangle(center), None, delta);
    assert_eq!(preview(&g,&pins(false)), preview(&graph(rectangle(center), Some(true), delta), &pins(false)));
    let points = [[-2.5,-3.5],[2.5,-3.5],[2.5,3.5],[-2.5,3.5]];
    let outer = (0..4).map(|i| ProfileSegment::Line { start:points[i],end:points[(i+1)%4] }).collect();
    let mut expected = create_extrude_profile(BodyId("cap-body".into()),
        &PlanarProfile { frame:Plane::xy(), outer, holes:vec![] },delta,TOL).unwrap();
    expected.placement = RigidPlacement::try_from(Plane{origin:center,..Plane::xy()}).unwrap();

    let mut host = KernelDocumentRegistryV2::default();
    rpc(&mut host, "layer", "open", json!({}));
    execute(&mut host,"layer",0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Exact output","parent":null,"material":null,"color":[24,64,110,255],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}));
    let baked = rpc(&mut host,"layer","bake_blueprint_exact",json!({"expectedRevision":1,
        "blueprint":{"graph":g,"outputs":pins(false),"layer":{"id":LAYER,"objects":[OBJECT]}}}));
    assert_eq!(baked["revision"],2);
    let stored = body(&checkpoint(&mut host,"layer",2),"cap-body");
    assert_eq!(serde_json::to_vec(&stored).unwrap(),serde_json::to_vec(&expected).unwrap());
    let read = read(&mut host,"layer",2);
    assert_eq!(read["views"].as_array().unwrap().len(),1);
    let objects = read["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(),1);
    assert_eq!(objects[0]["id"],OBJECT);
    assert_eq!(objects[0]["layer"],LAYER);
}

#[test]
fn circle_open_wall_and_separate_planar_cap_reuse_native_conic_extrusion() {
    let direction = Vec3::new(1.5, -0.5, 4.25);
    let source = json!({"kind":"curve.circle","params":{
        "radius":{"kind":"Float","value":2.25},
        "center":{"kind":"Vec3","value":{"x":5,"y":-4,"z":2}}
    }});
    let g = graph(source, Some(false), direction);
    assert_eq!(preview(&g,&pins(true)).as_array().unwrap().len(), 2);
    let mut host = KernelDocumentRegistryV2::default();
    rpc(&mut host, "circle", "open", json!({}));
    let receipt=rpc(&mut host,"circle","bake_blueprint_exact",json!({"expectedRevision":0,
        "blueprint":{"graph":g,"outputs":pins(false)}}));
    assert_eq!(receipt["revision"],1);
    let cap=body(&checkpoint(&mut host,"circle",1),"cap-body");
    assert_eq!(cap.shells[0].kind,ShellKind::Outer);
    near(measure(&cap).unwrap().volume, std::f64::consts::PI * 2.25 * 2.25 * direction.z);
}
