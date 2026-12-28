use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};
use tomo_nurbs::brep::v2::BrepBodyV2;

const CENTER: Vec3 = Vec3 { x: 4.1, y: 1.2, z: 0.6 };
const PIVOT: Vec3 = Vec3 { x: 0.135, y: -0.21, z: 0.19 };
const AXIS: Vec3 = Vec3 { x: 0.37, y: 0.51, z: 1.0 };
const DEGREES: f64 = 23.75;

fn vec(p: Vec3) -> Value { json!({"kind":"Vec3","value":{"x":p.x,"y":p.y,"z":p.z}}) }
fn f(value: f64) -> Value { json!({"kind":"Float","value":value}) }
fn node(id: &str, kind: &str, params: Value) -> Value { json!({"id":id,"kind":kind,"position":[0,0],"params":params}) }
fn link(from: &str, to: &str) -> Value {
    json!({"id":format!("{from}-{to}"),"from_node":from,"from_pin":"geometry","to_node":to,"to_pin":"geometry"})
}

fn blueprint(rotate: bool, origin: Vec3, normal: Vec3) -> Value {
    let mut nodes=vec![node("box","solid.box",json!({"center":vec(CENTER),"width":f(2.6),"depth":f(1.4),"height":f(1.8)}))];
    let mut wires=Vec::new();
    if rotate {
        nodes.push(node("rotate","transform.rotate_axis",json!({"angle_deg":f(DEGREES),"axis":vec(AXIS),"origin":vec(PIVOT)})));
        wires.push(link("box","rotate"));
    }
    nodes.push(node("mirror","transform.mirror",json!({"origin":vec(origin),"normal":vec(normal)})));
    wires.push(link(if rotate { "rotate" } else { "box" }, "mirror"));
    json!({"graph":{"version":"1","name":"World Mirror","description":"","nodes":nodes,"wires":wires},
        "outputs":[{"node":"mirror","port":"geometry","body":"mirrored"}]})
}

fn call(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request=json!({"protocolVersion":2,"documentId":doc,"op":op});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&request.to_string())).unwrap()
}
fn ok(reply: Value) -> Value { assert_eq!(reply["ok"],true,"{reply}"); reply }
fn checkpoint(host: &mut KernelDocumentRegistryV2, revision: u64) -> Value {
    ok(call(host,"mirror","checkpoint",json!({"expectedRevision":revision})))["result"]["archive"].clone()
}
fn read(host: &mut KernelDocumentRegistryV2, doc: &str, revision: u64) -> Value {
    ok(call(host,doc,"read",json!({"expectedRevision":revision,"chordTolerance":0.01})))["result"].clone()
}
fn reflect(v: Vec3, local_before: bool, c: Vec3, normal: Vec3) -> Vec3 {
    let p=if local_before {
        let (s,k)=DEGREES.to_radians().sin_cos();
        let axis=AXIS.normalize();
        let d=v-PIVOT;
        PIVOT+d*k+axis.cross(d)*s+axis*(axis.dot(d)*(1.-k))
    } else { v };
    let n=normal.normalize();
    p-n*(2.*(p-c).dot(n))
}

#[test]
fn ordinary_world_mirror_preserves_vertices_topology_mass_and_one_history() {
    let cases=[
        (false,Vec3::unit_x(),Vec3::unit_x()),
        (false,Vec3::new(1.,1.,0.),Vec3::new(1.,1.,0.)),
        (true,Vec3::unit_x(),Vec3::unit_x()),
        (true,Vec3::new(0.43,-1.2,0.72),Vec3::new(0.43,-1.2,0.72)),
        (true,Vec3::new(0.43,-1.2,0.72)*1e-150,Vec3::new(0.43,-1.2,0.72)),
    ];
    for (rotate, authored, normal) in cases {
        let g=blueprint(rotate,PIVOT,authored);
        let mut requested=g.clone();
        requested["chordTolerance"]=json!(0.01);
        let preview=ok(serde_json::from_str(&evaluate_exact_blueprint_v2(&requested.to_string())).unwrap());
        assert_eq!(preview["views"][0]["display"]["status"],"ready","{preview}");
        let mut session=KernelDocumentRegistryV2::default();
        ok(call(&mut session,"mirror","open",json!({})));
        let bake=ok(call(&mut session,"mirror","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":g})));
        assert_eq!(bake["revision"],1);
        let native=read(&mut session,"mirror",1);
        assert_eq!(native["undoDepth"],1);
        assert_eq!(native["views"],preview["views"]);
        let cp=checkpoint(&mut session,1);
        let document:Value=serde_json::from_str(cp.as_str().unwrap()).unwrap();
        let body:BrepBodyV2=serde_json::from_str(document["snapshots"][0]["archive"].as_str().unwrap()).unwrap();
        assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(8,12,6));
        let vertices:Vec<_>=body.vertices.iter().map(|u|body.placement.world_point(u.position).unwrap()).collect();
        for x in [-1.3,1.3] { for y in [-0.7,0.7] { for z in [-0.9,0.9] {
            let p=reflect(CENTER+Vec3::new(x,y,z),rotate,PIVOT,normal);
            assert!(vertices.iter().any(|v|v.distance(p)<1e-9),"missing world mirror corner {p:?}");
        }}}
        let mass=ok(call(&mut session,"mirror","execute",json!({"expectedRevision":1,"command":{"type":"mass_properties","entity":"mirrored"}})));
        let volume=mass["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap();
        assert!((volume-2.6*1.4*1.8).abs()<1e-8);
        ok(call(&mut session,"cold","stage_open",json!({"archive":cp})));
        assert_eq!(read(&mut session,"cold",1)["views"],preview["views"]);
        ok(call(&mut session,"cold","execute",json!({"expectedRevision":1,"command":{"type":"undo"}})));
        assert_eq!(read(&mut session,"cold",2)["views"],json!([]));
        ok(call(&mut session,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}})));
        assert_eq!(read(&mut session,"cold",3)["views"],preview["views"]);
    }
}

#[test]
fn zero_normal_does_not_define_a_mirror_plane_or_write_history() {
    let mut session=KernelDocumentRegistryV2::default();
    ok(call(&mut session,"mirror","open",json!({})));
    let before=checkpoint(&mut session,0);
    let request=blueprint(false,PIVOT,Vec3::zero());
    let result=call(&mut session,"mirror","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":request}));
    assert_eq!(result["ok"],false,"{result}");
    assert_eq!(checkpoint(&mut session,0),before);
}
