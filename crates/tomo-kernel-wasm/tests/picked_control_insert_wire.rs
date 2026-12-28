//! The serialized point is a shape edit, not a Greville or knot-only surrogate.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{ControlPoint, NurbsCurve, NurbsSurface};

const LAYER: &str = "2d32b1c0-c17d-42fa-a4ba-000000000001";
const OBJECT: &str = "2d32b1c0-c17d-42fa-a4ba-000000000002";
const ENTITY: &str = "picked-weighted-native";
struct Session { registry:KernelDocumentRegistryV2, document:&'static str, rev:u64 }
impl Session {
    fn wire(&mut self,op:&str,fields:Value)->Value {
        let mut q=json!({"protocolVersion":2,"documentId":self.document,"op":op});
        if op!="open"&&op!="stage_open"{q["expectedRevision"]=json!(self.rev);}
        q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let input=q.to_string();
        let raw=run_session_command_v2(&mut self.registry,&input);
        if std::env::var_os("TOMO_PICKED_CONTROL_WIRE").is_some(){
            println!("PICKED_CONTROL_WIRE {}",json!([input,raw]));
        }
        serde_json::from_str(&raw).unwrap()
    }
    fn call(&mut self,op:&str,fields:Value)->Value {
        let r=self.wire(op,fields);
        assert_eq!(r["ok"],true,"{r}");
        self.rev=r["revision"].as_u64().unwrap();
        r["result"].clone()
    }
    fn exec(&mut self,command:Value)->Value{self.call("execute",json!({"command":command}))}
    fn lattice(&mut self)->Value{
        self.call("query_control_lattice",json!({"entityIds":[ENTITY]}))["lattices"][0].clone()
    }
    fn archive(&mut self)->Value{self.call("checkpoint",json!({}))["archive"].clone()}
    fn read(&mut self)->Value{self.call("read",json!({"chordTolerance":0.001}))}
}
fn controls(row:&Value)->Vec<ControlPoint>{
    row["controls"].as_array().unwrap().iter().map(|p|{
        let x=|i:usize|p["position"][i].as_f64().unwrap();
        ControlPoint::new(Vec3::new(x(0),x(1),x(2)),p["weight"].as_f64().unwrap())
    }).collect()
}
fn knots(row:&Value,d:usize)->Vec<f64>{row["knots"][d].as_array().unwrap().iter().map(|p|p.as_f64().unwrap()).collect()}
fn section(d:f64)->Value{json!({"degree":3,"knots":[0,0,0,0,1,1,1,1],
    "controls":[[0.,d,0.,1.],[1.,1.1+d,0.,0.75],[3.,-0.3+d,0.,1.25],[4.,0.5+d,0.,1.]]})}

fn setup(geometry:Value,document:&'static str)->Session{
    let mut h=Session{registry:KernelDocumentRegistryV2::default(),document,rev:0};
    h.call("open",json!({}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Picked native shapes","parent":null,"color":[24,28,156,255],
        "plot_color":[0,0,0,255],"plot_weight_mm":0.1,"material":null,"visible":true,"locked":false,"expanded":true
    }}}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":LAYER,"object_id":OBJECT,"geometry":geometry
    }}}));
    h
}
fn apply(geometry:Value, direction:&str, surface:bool, v:f64){
    let mut h=setup(geometry,"picked-shape");
    let rotated = surface && direction=="v" && v>0.1;
    if rotated {
        h.exec(json!({"type":"transform_batch","targets":[{"kind":"entity","id":ENTITY}],
            "transform":{"kind":"rotate","world_pivot":{"x":0.,"y":0.,"z":0.},
            "world_axis":{"x":0.,"y":1.,"z":0.},"quarter_turns":1}}));
        h.exec(json!({"type":"transform_batch","targets":[{"kind":"entity","id":ENTITY}],
            "transform":{"kind":"move","world_displacement":{"x":8.,"y":-4.,"z":2.}}}));
    }
    let initial=h.read();
    let old=h.lattice();let old_archive=h.archive();let base=h.rev;
    let u=0.365;
    let point=if surface {
        let body=NurbsSurface::new(3,1,knots(&old,0),knots(&old,1),4,2,controls(&old)).unwrap();
        let normal=serde_json::from_value::<Vec3>(initial["views"][0]["display"]["placement"]["normal"].clone()).unwrap();
        if rotated { assert!(normal.x.abs()>0.99); }
        body.evaluate(u,v)+normal*0.27
    }else{
        let curve=NurbsCurve::new(3,knots(&old,0),controls(&old),false).unwrap();
        curve.evaluate(0.427)+Vec3::new(0.,0.,0.51)
    };
    let target=if surface{json!({"entity":ENTITY,"face":old["faceId"]})}else{json!({"entity":ENTITY})};
    let edit=json!({"type":"control_edit","edits":[{"target":target,
        "action":{"operation":"insert_picked","direction":direction,"point":point}
    }]});
    let s=h.exec(json!({"type":"preview","base_revision":base,"owner":ENTITY,"edit":edit}));
    let frame=&s["reply"]["output"];
    assert_eq!(frame["change"]["upserted"],json!([ENTITY]));
    let preview=h.call("read",json!({"entityIds":[ENTITY],"previewLease":frame["lease"],"chordTolerance":0.001}));
    assert_eq!(preview["views"][0]["display"]["status"],"ready");
    h.exec(json!({"type":"cancel_preview","lease":frame["lease"]}));
    assert_eq!(h.rev,base);
    assert_eq!(h.archive(),old_archive);
    h.exec(edit);
    assert_eq!(h.rev,base+1);
    let final_read=h.read();
    assert_eq!(final_read["views"],preview["views"]);
    assert_eq!(final_read["documentGraph"],initial["documentGraph"]);
    let after=h.lattice();
    let net=controls(&after);
    if surface {
        assert_eq!(after["faceId"],old["faceId"]);
        assert_eq!(after["degree"],json!([3,1]));
        let row=if direction=="u" {
            assert_eq!(after["dimensions"],json!([5,2]));
            assert_eq!(after["knots"][1],old["knots"][1]);
            NurbsCurve::new(1,knots(&after,1),net[4..6].to_vec(),false).unwrap()
        }else{
            assert_eq!(after["dimensions"],json!([4,3]));
            assert_eq!(after["knots"][0],old["knots"][0]);
            assert!(net.chunks_exact(3).zip(controls(&old).chunks_exact(2))
                .all(|(row,original)| row.iter().all(|c| c.weight==original[0].weight)));
            NurbsCurve::new(3,knots(&after,0),net.iter().skip(1).step_by(3).copied().collect(),false).unwrap()
        };
        assert!(row.evaluate(if direction=="u"{v}else{u}).distance(point)<1e-9);
        assert!(row.control_points.iter().any(|pole|pole.weight!=1.));
    }else{
        assert_eq!(after["dimensions"],json!([5]));
        assert_eq!(after["degree"],old["degree"]);
        assert_eq!(net[2].pos,point);
        assert!((net[2].weight-0.9635).abs()<1e-9);
        let orig=controls(&old);assert_eq!(net[0],orig[0]);assert_eq!(net[4],orig[3]);
    }
    let archive=h.archive();
    h.exec(json!({"type":"undo"}));assert_eq!(h.lattice(),old);
    h.exec(json!({"type":"redo"}));assert_eq!(h.lattice(),after);
    h.document="picked-native-cold";
    h.call("stage_open",json!({"archive":archive}));
    assert_eq!(h.lattice(),after);
    assert_eq!(h.read()["views"],final_read["views"]);
}

#[test]
fn picked_curve_is_an_authored_point_in_one_native_record() {
    let mut c=section(0.);
    c["type"]=json!("nurbs_curve");c["id"]=json!(ENTITY);c["closed"]=json!(false);
    apply(c,"u",false,0.429);
}
#[test]
fn picked_u_column_uses_a_true_natural_rational_sheet() {
    apply(json!({"type":"loft_sections","id":ENTITY,"sections":[section(0.),section(3.)]}),"u",true,0.429);
}
#[test]
fn picked_v_row_uses_a_true_natural_rational_sheet() {
    apply(json!({"type":"loft_sections","id":ENTITY,"sections":[section(0.),section(3.)]}),"v",true,0.429);
}

#[test]
fn picked_v_preserves_actual_shared_rational_weights_at_common_decimal_stations() {
    apply(json!({"type":"loft_sections","id":ENTITY,"sections":[section(0.),section(3.)]}),"v",true,0.05);
}

fn reconstructed(row:&Value)->NurbsSurface {
    let n=|field:&str,axis:usize| row[field][axis].as_u64().unwrap() as usize;
    NurbsSurface::new(n("degree",0),n("degree",1),knots(row,0),knots(row,1),
        n("dimensions",0),n("dimensions",1),controls(row)).unwrap()
}
fn consecutive(a:&str,b:&str) {
    let mut h=setup(json!({"type":"loft_sections","id":ENTITY,
        "sections":[section(0.),section(3.)]}),"consecutive-picked-directions");
    let before=h.lattice();
    for (i,d) in [a,b].into_iter().enumerate() {
        let old=h.lattice();let base=h.rev;
        let net=reconstructed(&old);
        let location=if i==0 {(0.35,0.39,0.12)}else{(0.68,0.62,0.08)};
        let point=net.evaluate(location.0,location.1)+Vec3::new(0.,0.,location.2);
        let command=json!({"type":"control_edit","edits":[{
            "target":{"entity":ENTITY,"face":old["faceId"]},
            "action":{"operation":"insert_picked","direction":d,"point":point}
        }]});
        let old_archive=h.archive();
        let p=h.exec(json!({"type":"preview","owner":ENTITY,"base_revision":base,"edit":command}));
        let frame=&p["reply"]["output"];
        let staged=h.call("read",json!({"entityIds":[ENTITY],"previewLease":frame["lease"],"chordTolerance":0.001}));
        assert_eq!(staged["views"][0]["display"]["status"],"ready");
        assert_eq!(staged["views"][0]["display"]["edgeSegmentIds"].as_array().unwrap()
            .iter().filter_map(Value::as_str).collect::<std::collections::BTreeSet<_>>().len(),4);
        h.exec(json!({"type":"cancel_preview","lease":frame["lease"]}));
        assert_eq!(h.archive(),old_archive);
        h.exec(command);
        assert_eq!(h.rev,base+1);
        assert_eq!(h.read()["views"],staged["views"]);
        let after=h.lattice();
        let dims=if i==1 {json!([5,3])}else if d=="u" {json!([5,2])}else{json!([4,3])};
        assert_eq!(after["dimensions"],dims);
        assert_eq!(after["faceId"],before["faceId"]);
    }
    let after=h.lattice();let display=h.read();let save=h.archive();let r=h.rev;
    let actual=reconstructed(&after);
    assert!(actual.control_points.chunks_exact(3).all(|col|col.iter().all(|p|p.weight==col[0].weight)));
    assert!(actual.evaluate(0.35,0.39).z>0.01);
    // This real interior-pole move reverses the late U cone and cannot
    // create an invalid preview or publish into the two accepted records.
    let bad_move=json!({"type":"control_edit","edits":[{
        "target":{"entity":ENTITY,"face":after["faceId"]},
        "action":{"operation":"move","edit_points":false,"points":[{"index":10,"point":{"x":-12.,"y":2.,"z":0.}}]}
    }]});
    let invalid=h.wire("execute",json!({"command":{"type":"preview","owner":ENTITY,
        "base_revision":r,"edit":bad_move}}));
    assert_ne!(invalid["ok"],true,"{invalid}");
    assert_eq!(invalid["error"]["code"],"geometryRejected");
    assert_eq!(h.archive(),save);
    for _ in 0..2{h.exec(json!({"type":"undo"}));}
    assert_eq!(h.lattice(),before);
    for _ in 0..2{h.exec(json!({"type":"redo"}));}
    assert_eq!(h.lattice(),after);
    h.document="consecutive-picked-directions-cold";
    h.call("stage_open",json!({"archive":save}));
    assert_eq!(h.lattice(),after);
    assert_eq!(h.read()["views"],display["views"]);
}
#[test]
fn picked_u_then_v_retains_the_same_valid_open_rational_sheet() { consecutive("u","v") }
#[test]
fn picked_v_then_u_retains_the_same_valid_open_rational_sheet() { consecutive("v","u") }
