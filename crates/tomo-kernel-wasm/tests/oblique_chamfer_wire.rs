//! Actual JSON session and cold document test for exact oblique chamfers.
use serde_json::{json,Value};
use tomo_geom::{Plane,Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{command::{EntityIdV2,KernelEntityV2},session::KernelSessionV2,Curve3D};
fn pt(p:[f64;2])->Vec3{Vec3::new(p[0],p[1],0.)}
fn rpc(r:&mut KernelDocumentRegistryV2,d:&str,op:&str,fields:Value)->Value{
    let mut req=json!({"documentId":d,"protocolVersion":2,"op":op});
    req.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw=req.to_string(); let reply=run_session_command_v2(r,&raw);
    println!("OBLIQUE_CHAMFER_WIRE {}",json!([raw,reply]));
    serde_json::from_str(&reply).unwrap()
}
fn exec(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64,cmd:Value)->Value{
    rpc(r,d,"execute",json!({"expectedRevision":rev,"command":cmd}))
}
fn checkpoint(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->String{
    rpc(r,d,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().to_owned()
}
fn setup(r:&mut KernelDocumentRegistryV2,d:&str,a:[[f64;2];2],b:[[f64;2];2]){
    assert_eq!(rpc(r,d,"open",json!({}))["revision"],0);
    for(i,(id,ends))in [("a",a),("b",b)].into_iter().enumerate(){
        assert_eq!(exec(r,d,i as u64,json!({"type":"line","id":id,"start":pt(ends[0]),"end":pt(ends[1])}))["revision"],i+1);
    }
}
fn cmd(extend:Option<bool>,d0:f64,d1:f64)->Value{
    let mut row=json!({"operation":"chamfer_2d","incoming":"a","outgoing":"b","connector":"c",
        "chart":Plane::xy(),"first_setback":d0,"second_setback":d1});
    if let Some(extend)=extend{row["operation"]=json!("chamfer_2d_directed");row["extend"]=json!(extend);}
    json!({"type":"curve_edit","edits":[row]})
}
fn line(s:&KernelSessionV2,id:&str,start:[f64;2],end:[f64;2]){
    let e=s.entity(&EntityIdV2(id.into())).unwrap();
    assert!(matches!(e,KernelEntityV2::Curve{curve,..} if *curve==Curve3D::Line{start:pt(start),end:pt(end)}));
}
#[test]
fn oblique_chamfer_connected_crossing_and_explicit_extension_cold(){
    for (id,a,b,extend) in [
        ("shared",[[-20.,0.],[0.,0.]],[[0.,0.],[12.,16.]],None),
        ("directed",[[-20.,0.],[0.,0.]],[[0.,0.],[12.,16.]],Some(false)),
        ("cross",[[-20.,0.],[10.,0.]],[[-6.,-8.],[12.,16.]],Some(false)),
        ("extend",[[-20.,0.],[-3.,0.]],[[6.,8.],[12.,16.]],Some(true)),
    ] {
        let mut r=KernelDocumentRegistryV2::default();setup(&mut r,id,a,b);
        let before=checkpoint(&mut r,id,2);
        let p=exec(&mut r,id,2,json!({"type":"preview","owner":"user","base_revision":2,"edit":cmd(extend,5.,10.)}));
        assert_eq!(p["ok"],true,"{p}");
        assert_eq!(checkpoint(&mut r,id,2),before);
        let lease=p["result"]["reply"]["output"]["lease"].clone();
        let commit=exec(&mut r,id,2,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(commit["revision"],3,"{commit}");
        let archive=checkpoint(&mut r,id,3);
        // Run cold open + undo/redo through the production wire as well:
        // native and browser replay must observe the same actual checkpoint.
        let cold = format!("{id}-reopen");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":archive}))["revision"],3);
        assert_eq!(checkpoint(&mut r,&cold,3),archive);
        for (rev,op) in [(3,"undo"),(4,"redo")] {
            assert_eq!(exec(&mut r,&cold,rev,json!({"type":op}))["revision"],rev+1);
            let frozen = checkpoint(&mut r,&cold,rev+1);
            let reopened = KernelSessionV2::import_checkpoint_json("history",&frozen).unwrap();
            if op == "undo" {
                assert!(reopened.entity(&EntityIdV2("c".into())).is_none());
                line(&reopened,"a",a[0],a[1]); line(&reopened,"b",b[0],b[1]);
            } else {
                line(&reopened,"a",a[0],[-5.,0.]); line(&reopened,"b",[6.,8.],b[1]);
                line(&reopened,"c",[-5.,0.],[6.,8.]);
            }
        }
        let mut s=KernelSessionV2::import_checkpoint_json("cold",&archive).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),archive);
        assert_eq!(s.history_depths(),(3,0));
        line(&s,"a",a[0],[-5.,0.]);line(&s,"b",[6.,8.],b[1]);line(&s,"c",[-5.,0.],[6.,8.]);
        use tomo_nurbs::brep::v2::command::KernelCommandV2;
        s.execute(KernelCommandV2::Undo{}).unwrap();
        assert!(s.entity(&EntityIdV2("c".into())).is_none());
        line(&s,"a",a[0],a[1]);line(&s,"b",b[0],b[1]);
        s.execute(KernelCommandV2::Redo{}).unwrap();line(&s,"c",[-5.,0.],[6.,8.]);
    }
}
#[test]
fn oblique_chamfer_refuses_unsafe_geometry_and_inexact_distances_atomically(){
    for (id,a,b,extend,distance) in [
        ("no-extend",[[-20.,0.],[-3.,0.]],[[6.,8.],[12.,16.]],false,5.),
        ("reverse",[[-20.,0.],[0.,0.]],[[12.,16.],[0.,0.]],true,5.),
        ("short",[[-3.,0.],[0.,0.]],[[0.,0.],[3.,4.]],false,5.),
        ("irrational-norm",[[-20.,0.],[0.,0.]],[[0.,0.],[20.,20.]],true,5.),
        ("inexact-setback",[[-20.,0.],[0.,0.]],[[0.,0.],[12.,16.]],false,1.),
        ("non-dyadic-corner",[[-20.,0.],[20.,0.]],[[-1.,-1.],[1.,5.]],false,5.),
        ("parallel",[[0.,0.],[3.,4.]],[[1.,0.],[4.,4.]],true,5.),
    ]{
        let mut r=KernelDocumentRegistryV2::default();setup(&mut r,id,a,b);
        let before=checkpoint(&mut r,id,2);
        let refusal=exec(&mut r,id,2,cmd(Some(extend),distance,distance));
        assert_eq!(refusal["ok"],false,"{id}: {refusal}");
        assert_eq!(checkpoint(&mut r,id,2),before);
    }
}
#[test]
fn oblique_chamfer_handles_two_oblique_perpendicular_supports_and_refuses_wrong_chart(){
    let mut r=KernelDocumentRegistryV2::default();
    let d="two-oblique";
    setup(&mut r,d,[[-12.,-16.],[0.,0.]],[[0.,0.],[-16.,12.]]);
    let initial=checkpoint(&mut r,d,2);
    let mut wrong=cmd(Some(false),5.,5.);
    wrong["edits"][0]["chart"]["origin"]["z"]=json!(1.);
    assert_eq!(exec(&mut r,d,2,wrong)["ok"],false);
    assert_eq!(checkpoint(&mut r,d,2),initial);
    let response=exec(&mut r,d,2,cmd(Some(false),5.,5.));
    assert_eq!(response["revision"],3,"{response}");
    let s=KernelSessionV2::import_checkpoint_json("both-cold",&checkpoint(&mut r,d,3)).unwrap();
    line(&s,"a",[-12.,-16.],[-3.,-4.]);
    line(&s,"b",[-4.,3.],[-16.,12.]);
    line(&s,"c",[-3.,-4.],[-4.,3.]);
}

#[test]
fn oblique_authored_corner_cannot_create_an_unowned_connector() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="authored-corner";
    let layer="00000000-0000-0000-0000-00000000000a";
    let document=|kind:&str,edit:Value| json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}});
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    let attrs=json!({"id":layer,"name":"Walls","parent":null,"material":null,
        "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true});
    assert_eq!(exec(&mut r,d,0,document("initialize",attrs))["revision"],1);
    for (n,id,start,end) in [
        (1u64,"a",[-20.,0.],[0.,0.]),(2,"b",[0.,0.],[12.,16.])
    ] {
        let geometry=json!({"type":"line","id":id,"start":pt(start),"end":pt(end)});
        let row=json!({"object_id":format!("00000000-0000-0000-0000-{n:012x}"),"layer":layer,"geometry":geometry});
        assert_eq!(exec(&mut r,d,n,document("create_on_layer",row))["revision"],n+1);
    }
    let before=checkpoint(&mut r,d,3);
    for op in [None,Some(false)] {
        let edit=cmd(op,5.,10.);
        let preview=json!({"type":"preview","owner":"user","base_revision":3,"edit":edit});
        for command in [preview,edit] {
            let reply=exec(&mut r,d,3,command);
            assert_eq!(reply["ok"],false,"unowned connector or uncommittable preview: {reply}");
            assert_eq!(reply["revision"],3);
            assert!(reply["error"]["message"].as_str().unwrap().contains("graph-owned connector"));
            assert_eq!(checkpoint(&mut r,d,3),before);
        }
    }
}
