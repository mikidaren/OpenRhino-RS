use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};
use tomo_nurbs::brep::v2::{BrepBodyV2, Surface3D};

const BOX_CENTER: Vec3 = Vec3 { x: 4.1, y: 1.2, z: 0.6 };
const BOX_HALF: Vec3 = Vec3 { x: 1.3, y: 0.7, z: 0.9 };
const PIVOT: Vec3 = Vec3 { x: 0.135, y: -0.21, z: 0.19 };
const AXIS: Vec3 = Vec3 { x: 0.37, y: 0.51, z: 1.0 };
fn pin(kind: &str, value: Value) -> Value { json!({"kind":kind,"value":value}) }
fn vec(p: Vec3) -> Value { pin("Vec3", json!({"x":p.x,"y":p.y,"z":p.z})) }
fn float(f: f64) -> Value { pin("Float", json!(f)) }
fn floats(f: &[f64]) -> Value { pin("FloatList", json!(f)) }
fn point(v: &Value) -> Vec3 { Vec3::new(v["x"].as_f64().unwrap(),v["y"].as_f64().unwrap(),v["z"].as_f64().unwrap()) }
fn node(id: &str, kind: &str, params: Value) -> Value { json!({"id":id,"kind":kind,"position":[0,0],"params":params}) }
fn body_box(id: &str) -> Value {
    node(id,"solid.box",json!({"center":vec(BOX_CENTER),"width":float(2.6),"depth":float(1.4),"height":float(1.8)}))
}
fn wire(src: &str, port: &str, dst: &str, input: &str) -> Value {
    json!({"id":format!("{src}/{port}/{dst}/{input}"),"from_node":src,"from_pin":port,"to_node":dst,"to_pin":input})
}
fn graph(nodes: Vec<Value>, wires: Vec<Value>) -> Value {
    json!({"version":"1","name":"Exact transform matching","description":"","nodes":nodes,"wires":wires})
}
fn rotate(n: &str, angles: Value) -> Value {
    node(n,"transform.rotate_axis",json!({"origin":vec(PIVOT),"axis":vec(AXIS),"angle_deg":angles}))
}
fn scale_xyz(n: &str, x: Value, y: Value, z: Value) -> Value {
    node(n,"transform.scale_xyz",json!({"center":vec(PIVOT),"sx":x,"sy":y,"sz":z}))
}
fn request(graph: &Value, outputs: Value) -> Value { json!({"graph":graph,"outputs":outputs}) }
fn preview(graph: &Value, outputs: Value) -> Value {
    let mut req=request(graph,outputs);
    req["chordTolerance"]=json!(0.01);
    serde_json::from_str(&evaluate_exact_blueprint_v2(&req.to_string())).unwrap()
}
fn send(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap()
}
fn ok(v: Value) -> Value { assert_eq!(v["ok"], true, "{v}"); v }
fn world_bounds(v: &Value) -> [Vec3; 2] {
    let (mut lo, mut hi)=(Vec3::new(f64::INFINITY,f64::INFINITY,f64::INFINITY),Vec3::new(f64::NEG_INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY));
    let display=&v["display"];
    let place=&display["placement"];
    for local in display["positions"].as_array().unwrap() {
        let p=point(&place["origin"])+point(&place["x_axis"])*local[0].as_f64().unwrap()
            +point(&place["y_axis"])*local[1].as_f64().unwrap()+point(&place["normal"])*local[2].as_f64().unwrap();
        lo=Vec3::new(lo.x.min(p.x),lo.y.min(p.y),lo.z.min(p.z));
        hi=Vec3::new(hi.x.max(p.x),hi.y.max(p.y),hi.z.max(p.z));
    }
    [lo,hi]
}
fn rotated(p: Vec3, deg: f64) -> Vec3 {
    let (sin,cos)=deg.rem_euclid(360.).to_radians().sin_cos();
    let axis=AXIS.normalize();
    let local=p-PIVOT;
    PIVOT+local*cos+axis.cross(local)*sin+axis*(axis.dot(local)*(1.-cos))
}
fn world_scaled(p: Vec3, f: Vec3) -> Vec3 {
    let d=p-PIVOT;
    PIVOT+Vec3::new(d.x*f.x,d.y*f.y,d.z*f.z)
}
fn box_corners(map: impl Fn(Vec3)->Vec3) -> Vec<Vec3> {
    let mut p=Vec::new();
    for x in [-1.,1.] { for y in [-1.,1.] { for z in [-1.,1.] {
        p.push(map(BOX_CENTER+Vec3::new(BOX_HALF.x*x,BOX_HALF.y*y,BOX_HALF.z*z)));
    }}}
    p
}
fn box_expected(map: impl Fn(Vec3)->Vec3) -> [Vec3;2] {
    let p=box_corners(map);
    let get=|axis: fn(Vec3)->f64| {
        p.iter().copied().map(axis).fold((f64::INFINITY,f64::NEG_INFINITY),|(lo,hi),x|(lo.min(x),hi.max(x)))
    };
    let (x,y,z)=(get(|p|p.x),get(|p|p.y),get(|p|p.z));
    [Vec3::new(x.0,y.0,z.0),Vec3::new(x.1,y.1,z.1)]
}
fn close(actual: Vec3, expected: Vec3) {
    assert!(actual.distance(expected)<3e-5,"{actual:?} != {expected:?}");
}
fn check_bounds(view: &Value, expected: [Vec3; 2]) {
    assert_eq!(view["display"]["status"],"ready");
    for (a,e) in world_bounds(view).into_iter().zip(expected) { close(a,e); }
}

#[test]
fn rotate_list_and_world_xyz_roll_through_one_exact_bake() {
    let g=graph(vec![
        body_box("box"),
        node("angles","input.float_list",json!({"values":floats(&[23.75,405.])})),
        rotate("rotate",float(0.)),
        scale_xyz("scale",float(1.),float(0.85),floats(&[0.80,1.1,1.27])),
        node("x-scale","input.float_list",json!({"values":floats(&[1.13,1.38])})),
    ],vec![
        wire("box","geometry","rotate","geometry"),wire("angles","values","rotate","angle_deg"),
        wire("rotate","geometry","scale","geometry"),wire("x-scale","values","scale","sx"),
    ]);
    let outputs=json!([{"node":"scale","port":"geometry","body":"result"}]);
    let p=ok(preview(&g,outputs));
    assert_eq!(p["groups"],json!([{"body":"result","members":["result:item:0","result:item:1","result:item:2"]}]));
    let expected=[
        (23.75,Vec3::new(1.13,0.85,0.80)),
        (405.,Vec3::new(1.38,0.85,1.1)),
        (405.,Vec3::new(1.38,0.85,1.27)),
    ];
    for (v,(angle,f)) in p["views"].as_array().unwrap().iter().zip(expected) {
        check_bounds(v,box_expected(|p|world_scaled(rotated(p,angle),f)));
    }
    let mut host=KernelDocumentRegistryV2::default();
    ok(send(&mut host,"original","open",json!({})));
    let cp=|host:&mut KernelDocumentRegistryV2,rev| ok(send(host,"original","checkpoint",json!({"expectedRevision":rev})))["result"]["archive"].clone();
    let blank=cp(&mut host,0);
    let selected=json!([{"node":"scale","port":"geometry","item":0,"body":"result:item:0"},{"node":"scale","port":"geometry","item":1,"body":"result:item:1"},{"node":"scale","port":"geometry","item":2,"body":"result:item:2"}]);
    let partial=send(&mut host,"original","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":request(&g,json!([selected[0]]))}));
    assert_eq!(partial["ok"],false); assert_eq!(cp(&mut host,0),blank);
    assert_eq!(ok(send(&mut host,"original","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":request(&g,selected)})))["revision"],1);
    let read=|rev|json!({"expectedRevision":rev,"chordTolerance":0.01});
    let rows=ok(send(&mut host,"original","read",read(1)));
    assert_eq!(rows["result"]["undoDepth"],1);
    assert_eq!(rows["result"]["views"],p["views"]);
    let archived: Value=serde_json::from_str(cp(&mut host,1).as_str().unwrap()).unwrap();
    let bodies:Vec<BrepBodyV2>=archived["snapshots"].as_array().unwrap().iter()
        .map(|s| serde_json::from_str(s["archive"].as_str().unwrap()).unwrap()).collect();
    for (i,(angle,f)) in expected.into_iter().enumerate() {
        let id=format!("result:item:{i}");
        let body=bodies.iter().find(|b| b.id.0==id).unwrap();
        assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(8,12,6));
        let corners=box_corners(|p|world_scaled(rotated(p,angle),f));
        for p in corners {
            assert!(body.vertices.iter().any(|v| {
                body.placement.world_point(v.position).is_ok_and(|u|u.distance(p)<1e-9)
            }),"missing exact world corner {p:?}");
        }
        let mass=ok(send(&mut host,"original","execute",json!({"expectedRevision":1,"command":{
            "type":"mass_properties","entity":format!("result:item:{i}")
        }})));
        let volume=mass["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap();
        assert!((volume-2.6*1.4*1.8*f.x*f.y*f.z).abs()<1e-8);
    }
    assert_eq!(ok(send(&mut host,"original","execute",json!({"expectedRevision":1,"command":{"type":"undo"}})))["revision"],2);
    assert_eq!(ok(send(&mut host,"original","read",read(2)))["result"]["views"],json!([]));
    let undone=cp(&mut host,2);
    assert_eq!(ok(send(&mut host,"cold","stage_open",json!({"archive":undone})))["revision"],2);
    assert_eq!(ok(send(&mut host,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}})))["revision"],3);
    assert_eq!(ok(send(&mut host,"cold","read",read(3)))["result"]["views"],p["views"]);
}

#[test]
fn numeric_scale_broadcasts_and_empty_required_branches_stay_empty() {
    let centers=[Vec3::new(3.2,1.4,0.3),Vec3::new(2.5,-3.1,0.9)];
    let sphere=node("spheres","solid.sphere",json!({"center": pin("Vec3List", json!(centers.map(|p|vec(p)["value"].clone()))),"radius":float(0.8)}));
    let scale=|f|node("scale","transform.scale",json!({"factor":f,"center":vec(PIVOT)}));
    let outputs=json!([{"node":"scale","port":"geometry","body":"scaled"},{"node":"box","port":"geometry","body":"healthy"}]);
    let make=|f| graph(vec![sphere.clone(),scale(f),body_box("box")],vec![wire("spheres","geometry","scale","geometry")]);
    let full=ok(preview(&make(floats(&[0.65,1.2,1.7])),outputs.clone()));
    assert_eq!(full["groups"],json!([{"body":"scaled","members":["scaled:item:0","scaled:item:1","scaled:item:2"]}]));
    let rows=full["views"].as_array().unwrap();
    for (i,f) in [0.65,1.2,1.7].into_iter().enumerate() {
        let c=world_scaled(centers[i.min(1)],Vec3::new(f,f,f));
        let d=Vec3::new(1.,1.,1.)*(f*0.8);
        assert_eq!(rows[i]["display"]["status"],"ready");
        // These are tessellated sphere extrema; use the display's own
        // chord error rather than treating its vertex set as exact support.
        for (a,e) in world_bounds(&rows[i]).into_iter().zip([c-d,c+d]) {
            assert!(a.distance(e)<0.012,"{a:?} != {e:?}");
        }
    }
    let empty=ok(preview(&make(floats(&[])),outputs.clone()));
    assert_eq!(empty["groups"],json!([{"body":"scaled","members":[]}]));
    assert_eq!(empty["views"].as_array().unwrap().len(),1);
    assert_eq!(empty["views"][0]["entityId"],"healthy");
    let scalar=ok(preview(&make(float(1.2)),outputs));
    assert_eq!(scalar["groups"][0]["members"].as_array().unwrap().len(),2);
    let empty_bodies=graph(vec![
        node("spheres","solid.sphere",json!({"center":pin("Vec3List",json!([])),"radius":float(0.8)})),
        rotate("rotate",floats(&[20.,40.])),
    ],vec![wire("spheres","geometry","rotate","geometry")]);
    let r=ok(preview(&empty_bodies,json!([{"node":"rotate","port":"geometry","body":"empty"}])));
    assert_eq!(r["groups"],json!([{"body":"empty","members":[]}]));
    assert_eq!(r["views"],json!([]));
}

#[test]
fn certified_affine_scale_preserves_weighted_open_surface_and_natural_topology() {
    let curve=|id,y:f64| node(id,"nurbs.curve_high_degree",json!({
        "degree":pin("Int",json!(2)),
        "points_json":pin("String",json!(json!([[0.,y,0.],[2.,y,0.6],[4.,y,0.]]).to_string())),
        "weights_json":pin("String",json!("[1,0.75,1]"))
    }));
    let g=graph(vec![curve("a",0.),curve("b",4.),node("sections","list.collect_curves",json!({})),
        node("loft","nurbs.loft",json!({})),rotate("rotate",float(23.75)),
        scale_xyz("scale",float(1.13),float(0.85),float(1.27))],
        vec![wire("a","curve","sections","c0"),wire("b","curve","sections","c1"),
             wire("sections","curves","loft","curves"),wire("loft","geometry","rotate","geometry"),
             wire("rotate","geometry","scale","geometry")]);
    let targets=json!([{"node":"scale","port":"geometry","body":"scaled-loft"}]);
    let p=ok(preview(&g,targets.clone()));
    assert_eq!(p["views"][0]["display"]["status"],"ready","{p}");
    let mut host=KernelDocumentRegistryV2::default();
    ok(send(&mut host,"sheets","open",json!({})));
    ok(send(&mut host,"sheets","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":request(&g,targets)})));
    let checkpoint=ok(send(&mut host,"sheets","checkpoint",json!({"expectedRevision":1})));
    let archive:Value=serde_json::from_str(checkpoint["result"]["archive"].as_str().unwrap()).unwrap();
    let body:BrepBodyV2=serde_json::from_str(archive["snapshots"][0]["archive"].as_str().unwrap()).unwrap();
    assert_eq!(body.faces.len(),1);
    assert_eq!(body.edges.len(),4);
    let Surface3D::NurbsSurface { surface }=&body.faces[0].surface else {panic!("expected exact NURBS")};
    assert_eq!(surface.control_points.iter().map(|p|p.weight).collect::<Vec<_>>(),vec![1.,1.,0.75,0.75,1.,1.]);
    let world=body.placement.world_point(surface.evaluate(0.0,1.0)).unwrap();
    let expected=world_scaled(rotated(Vec3::new(0.,4.,0.),23.75),Vec3::new(1.13,0.85,1.27));
    assert!(world.distance(expected)<1e-9, "{world:?} != {expected:?}");
}
