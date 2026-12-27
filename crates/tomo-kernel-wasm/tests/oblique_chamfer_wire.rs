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

fn uid(n:u64)->String {format!("00000000-0000-0000-0000-{n:012x}")}
fn document(kind:&str,edit:Value)->Value {json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})}
fn layer(n:u64,parent:Option<u64>)->Value{
    json!({"id":uid(n),"name":format!("Layer {n}"),"parent":parent.map(uid),"material":null,
      "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}
fn owned_setup(r:&mut KernelDocumentRegistryV2,d:&str,mode:&str)->u64{
    assert_eq!(rpc(r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(r,d,0,document("initialize",layer(10,None)))["revision"],1);
    assert_eq!(exec(r,d,1,document("layer",json!([{"kind":"create","layer":layer(11,Some(10))}])))["revision"],2);
    for (n,id,start,end) in [(2,"a",[-20.,0.],[0.,0.]),(3,"b",[0.,0.],[0.,20.]),(4,"sentinel",[30.,0.],[31.,0.])] {
        let geometry=json!({"type":"line","id":id,"start":pt(start),"end":pt(end)});
        let v=if mode=="loose"&&id=="b"{geometry}else{
            document("create_on_layer",json!({"object_id":uid(n),"layer":uid(if mode=="different"&&id=="b"{10}else{11}),"geometry":geometry}))
        };
        assert_eq!(exec(r,d,n,v)["revision"],n+1);
    }
    let extra=match mode {
        "hidden"=>Some(document("layer",json!([{"kind":"set_visibility","id":uid(10),"visible":false}]))),
        "locked"=>Some(document("layer",json!([{"kind":"set_locked","id":uid(10),"locked":true}]))),
        "object-hidden"=>Some(document("properties",json!([{"type":"set_visibility","target":uid(2),"visible":false}]))),
        "group"=>Some(document("group",json!({"op":"group","id":uid(20),"name":"linked","members":[uid(2),uid(4)]}))),
        "block"=>Some(document("block",json!({"operation":"define","definition":{"id":uid(20),"name":"linked","description":"","url":"","url_tag":"","units":0,"metres_per_unit":1.,"custom_unit_name":"","members":[uid(2),uid(4)]},"model_objects":[uid(2),uid(4)]}))),
        "object-material"=>{
            let material=json!({"id":uid(21),"name":"brick","plugin_id":null,"ambient":[2,3,4,0],"diffuse":[173,77,47,0],"emission":[0,0,0,0],"specular":[0,0,0,0],"reflection":[0,0,0,0],"transparent":[0,0,0,0],"ior":1.5,"reflectivity":0.25,"shine":12.,"transparency":0.125,"shareable":true,"disable_lighting":false,"fresnel":true,"reflection_glossiness":0.25,"refraction_glossiness":0.5,"fresnel_ior":1.54,"render_material_id":null,"use_texture_alpha":false});
            assert_eq!(exec(r,d,5,document("create_material",material))["revision"],6);
            assert_eq!(exec(r,d,6,document("properties",json!([{"type":"set_material","target":uid(2),"binding":{"kind":"object","material":uid(21)}}])))["revision"],7);return 7;
        }
        _=>None,
    };
    if let Some(cmd)=extra{assert_eq!(exec(r,d,5,cmd)["revision"],6);6}else{5}
}
fn read(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->Value{
    let reply=rpc(r,d,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}));
    assert_eq!(reply["ok"],true);
    reply["result"].clone()
}
fn owned_row<'a>(read:&'a Value,id:&str)->&'a Value{
    read["documentGraph"]["objects"].as_array().unwrap().iter().find(|r|r["entityId"]==id).unwrap()
}
#[test]
fn cardinal_chamfer_connector_authored_atomic_cold_ids() {
    for (d,mode) in [("owned-shared",None),("owned-directed",Some(false))] {
        let mut r=KernelDocumentRegistryV2::default();let rev=owned_setup(&mut r,d,"same");
        let before=read(&mut r,d,rev);let frozen=checkpoint(&mut r,d,rev);
        let draft=json!({"type":"preview","owner":"user","base_revision":rev,"edit":cmd(mode,5.,10.)});
        // Inspect the actual native candidate graph, which the existing
        // targeted-display wire does not send in full.
        use tomo_nurbs::brep::v2::command::{KernelCommandV2, KernelOutputV2};
        use tomo_nurbs::brep::v2::session_document::{DocumentGeometryV2,DocumentMaterialSourceV2};
        let mut native=KernelSessionV2::import_checkpoint_json("native-candidate",&frozen).unwrap();
        let result=native.execute(serde_json::from_value(draft.clone()).unwrap()).unwrap();
        let KernelOutputV2::Preview{lease:native_lease,change}=result.output else {panic!("missing candidate")};
        let graph=native.preview_document_graph(&native_lease).unwrap().unwrap();
        let connector=graph.objects.iter().find(|r|matches!(&r.geometry,DocumentGeometryV2::SessionEntity{id} if id.0=="c")).unwrap();
        assert_eq!(connector.layer.0,uid(11));assert_eq!(connector.material_source,DocumentMaterialSourceV2::Layer);
        assert!(connector.material.is_none());
        let new_id=connector.id.0.clone();assert_eq!(serde_json::to_value(&change.document_upserted).unwrap(),json!([new_id]));
        let graph=graph.clone();assert_eq!(native.export_checkpoint_json().unwrap(),frozen);
        native.execute(KernelCommandV2::CommitPreview{lease:native_lease}).unwrap();
        assert_eq!(native.document_graph(),Some(&graph));
        let p=exec(&mut r,d,rev,draft);
        assert_eq!(p["ok"],true,"{p}");
        assert_eq!(p["result"]["reply"]["output"]["change"]["document_upserted"],json!([new_id]));assert_eq!(checkpoint(&mut r,d,rev),frozen);
        let first_lease=p["result"]["reply"]["output"]["lease"].clone();
        let preview=rpc(&mut r,d,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"entityIds":["a","b","c"],"previewLease":first_lease}));
        assert_eq!(preview["ok"],true);assert_eq!(preview["result"]["views"].as_array().unwrap().len(),3);
        assert_eq!(read(&mut r,d,rev),before);
        assert_eq!(exec(&mut r,d,rev,json!({"type":"cancel_preview","lease":first_lease}))["ok"],true);
        assert_eq!(exec(&mut r,d,rev,json!({"type":"commit_preview","lease":first_lease}))["ok"],false);
        assert_eq!(checkpoint(&mut r,d,rev),frozen);
        let p=exec(&mut r,d,rev,json!({"type":"preview","owner":"user","base_revision":rev,"edit":cmd(mode,5.,10.)}));
        let lease=p["result"]["reply"]["output"]["lease"].clone();
        assert_ne!(first_lease,lease);
        let committed=exec(&mut r,d,rev,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(committed["revision"],rev+1,"{committed}");
        let after=read(&mut r,d,rev+1);
        assert_eq!(after["views"].as_array().unwrap().len(),4);
        assert_eq!(&after["views"].as_array().unwrap()[..3],preview["result"]["views"].as_array().unwrap());
        assert_eq!(after["documentGraph"]["objects"].as_array().unwrap().len(),4,"connector lacks authored row: {after}");
        for id in ["a","b","sentinel"]{assert_eq!(owned_row(&after,id),owned_row(&before,id));}
        let row=owned_row(&after,"c");assert_eq!(row["layer"],uid(11));assert_eq!(row["material_source"],"layer");
        let id=row["id"].as_str().unwrap();assert_eq!(id,new_id);
        assert_eq!(committed["result"]["reply"]["output"]["change"]["document_upserted"],json!([id]));
        assert_ne!(id,uid(2));assert_ne!(id,uid(3));assert_ne!(id,uid(4));
        let archive=checkpoint(&mut r,d,rev+1);let s=KernelSessionV2::import_checkpoint_json("cold",&archive).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),archive);
        assert_eq!(s.history_depths(),((rev+1) as usize,0));
        line(&s,"a",[-20.,0.],[-5.,0.]);line(&s,"b",[0.,10.],[0.,20.]);line(&s,"c",[-5.,0.],[0.,10.]);line(&s,"sentinel",[30.,0.],[31.,0.]);
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":archive}))["revision"],rev+1);
        assert_eq!(read(&mut r,&cold,rev+1),after);
        assert_eq!(exec(&mut r,&cold,rev+1,json!({"type":"undo"}))["revision"],rev+2);
        let undone=read(&mut r,&cold,rev+2);
        for field in ["views","documentGraph"]{assert_eq!(undone[field],before[field]);}
        assert_eq!(exec(&mut r,&cold,rev+2,json!({"type":"redo"}))["revision"],rev+3);
        let redone=read(&mut r,&cold,rev+3);
        for field in ["views","documentGraph"]{assert_eq!(redone[field],after[field]);}
        // Undo and branch: old geometry and document identity remain
        // reserved even after dropping the redo arm. New connector gets
        // its own deterministic native UUID and cold history survives.
        assert_eq!(exec(&mut r,&cold,rev+3,json!({"type":"undo"}))["revision"],rev+4);
        let undo_archive=checkpoint(&mut r,&cold,rev+4);
        assert_eq!(exec(&mut r,&cold,rev+4,cmd(mode,5.,10.))["ok"],false);
        assert_eq!(checkpoint(&mut r,&cold,rev+4),undo_archive);
        let mut next=cmd(mode,5.,10.);next["edits"][0]["connector"]=json!("c2");
        assert_eq!(exec(&mut r,&cold,rev+4,next)["revision"],rev+5);
        let branch=read(&mut r,&cold,rev+5);assert_ne!(owned_row(&branch,"c2")["id"],id);
        let branched=checkpoint(&mut r,&cold,rev+5);
        let restored=KernelSessionV2::import_checkpoint_json("branch-cold",&branched).unwrap();
        assert_eq!(restored.export_checkpoint_json().unwrap(),branched);
        let mut tampered:Value=serde_json::from_str(&branched).unwrap();
        let witnessed=tampered["edits"].as_array_mut().unwrap().iter_mut().find(|e|e.get("mixed_witness").is_some()).unwrap();
        witnessed["mixed_witness"]["operation"]["edits"][0]["first_setback"]=json!(4.);
        assert!(KernelSessionV2::import_checkpoint_json("bad-witness",&tampered.to_string()).is_err());
    }
}
#[test]
fn cardinal_chamfer_refuses_ambiguous_authored_context_atomically() {
    for (d,mode) in [("mixed-layers","different"),("mixed-loose","loose"),("hidden-parent","hidden"),
        ("locked-parent","locked"),("hidden-object","object-hidden"),("grouped","group"),("block-member","block"),("object-material","object-material"),("compound","compound")] {
        let mut r=KernelDocumentRegistryV2::default();let rev=owned_setup(&mut r,d,mode);
        let archive=checkpoint(&mut r,d,rev);let mut edit=cmd(Some(false),5.,10.);
        if mode=="compound" {
            edit["edits"].as_array_mut().unwrap().push(cmd(None,5.,10.)["edits"][0].clone());
        }
        let p=json!({"type":"preview","owner":"user","base_revision":rev,"edit":edit});
        for c in [p,edit] {
            let reply=exec(&mut r,d,rev,c);assert_eq!(reply["ok"],false,"{d}: {reply}");
            assert_eq!(reply["revision"],rev);assert_eq!(checkpoint(&mut r,d,rev),archive);
        }
    }
}

#[test]
fn cardinal_chamfer_lease_expires_when_owner_layer_changes() {
    let mut r=KernelDocumentRegistryV2::default();let d="owner-revision";
    let rev=owned_setup(&mut r,d,"same");
    let before=checkpoint(&mut r,d,rev);
    let p=exec(&mut r,d,rev,json!({"type":"preview","owner":"user","base_revision":rev,"edit":cmd(Some(false),5.,10.)}));
    let lease=p["result"]["reply"]["output"]["lease"].clone();
    assert_eq!(p["ok"],true);assert_eq!(checkpoint(&mut r,d,rev),before);
    let lock=document("layer",json!([{"kind":"set_locked","id":uid(10),"locked":true}]));
    assert_eq!(exec(&mut r,d,rev,lock)["revision"],rev+1);
    let locked=checkpoint(&mut r,d,rev+1);
    for request in [json!({"type":"commit_preview","lease":lease}),cmd(Some(false),5.,10.)] {
        assert_eq!(exec(&mut r,d,rev+1,request)["ok"],false);
        assert_eq!(checkpoint(&mut r,d,rev+1),locked);
    }
    assert_eq!(rpc(&mut r,d,"read",json!({"expectedRevision":rev+1,"entityIds":["a","b","c"],"previewLease":lease,"chordTolerance":0.001}))["ok"],false);
    let after=read(&mut r,d,rev+1);
    assert_eq!(after["documentGraph"]["objects"].as_array().unwrap().len(),3);
    assert_eq!(after["undoDepth"],rev+1);
}

#[test]
fn mouse_fillet_graph_preview_cold_undo_keeps_rows_and_one_connector(){
    let mut r=KernelDocumentRegistryV2::default();
    let d="paint-fillet";
    let rev=owned_setup(&mut r,d,"different");
    let before=read(&mut r,d,rev);
    let command=json!({"type":"curve_edit","edits":[{"operation":"fillet_2d_directed","incoming":"a",
        "outgoing":"b","connector":"c","chart":Plane::xy(),"radius":1.27387432873,"engineering":true,"extend":true}]});
    let preview=exec(&mut r,d,rev,json!({"type":"preview","owner":"user","base_revision":rev,"edit":command}));
    assert_eq!(preview["ok"],true,"{preview}");
    let lease=&preview["result"]["reply"]["output"]["lease"];
    let painted=rpc(&mut r,d,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"entityId":"c","previewLease":lease}));
    assert_eq!(painted["ok"],true,"{painted}");
    assert_eq!(read(&mut r,d,rev),before);
    let applied=exec(&mut r,d,rev,json!({"type":"commit_preview","lease":lease}));
    assert_eq!(applied["revision"],rev+1,"{applied}");
    let after=read(&mut r,d,rev+1);
    for id in ["a","b","sentinel"]{assert_eq!(owned_row(&after,id),owned_row(&before,id));}
    assert_eq!(owned_row(&after,"c")["layer"],uid(11));
    let archive=checkpoint(&mut r,d,rev+1);
    let cold="paint-fillet-cold";
    assert_eq!(rpc(&mut r,cold,"stage_open",json!({"archive":archive}))["revision"],rev+1);
    assert_eq!(exec(&mut r,cold,rev+1,json!({"type":"undo"}))["revision"],rev+2);
    let undone=read(&mut r,cold,rev+2);
    assert_eq!(undone["documentGraph"],before["documentGraph"]);
    assert_eq!(undone["views"],before["views"]);
    assert_eq!(exec(&mut r,cold,rev+2,json!({"type":"redo"}))["revision"],rev+3);
    let redone=read(&mut r,cold,rev+3);
    assert_eq!(redone["documentGraph"],after["documentGraph"]);
    assert_eq!(redone["views"],after["views"]);
}

#[test]
fn picked_chamfer_preserves_tilted_retained_sides_in_one_authored_edit() {
    let corner=Vec3::new(10.,20.,30.);
    let u=Vec3::unit_x();
    let y=Vec3::new(0.,0.8,0.6);
    let v=(u+y).normalize();
    let chart=Plane{origin:corner,x_axis:u,y_axis:y,normal:u.cross(y)};
    let sources=[[corner-u*10.,corner+u*10.],[corner-(u+y)*10.,corner+(u+y)*10.]];
    for (d,side,keep) in [("starts",-1.,0),("ends",1.,1)] {
        let mut r=KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        assert_eq!(exec(&mut r,d,0,document("initialize",layer(10,None)))["revision"],1);
        for (i,(id,[start,end])) in ["a","b"].into_iter().zip(sources).enumerate() {
            let n=(i+1) as u64;
            let row=json!({"object_id":uid(n),"layer":uid(10),"geometry":{"type":"line","id":id,"start":start,"end":end}});
            assert_eq!(exec(&mut r,d,n,document("create_on_layer",row))["revision"],n+1);
        }
        let before=read(&mut r,d,3);
        let archive=checkpoint(&mut r,d,3);
        let mut command=cmd(Some(true),0.3,1.);
        command["edits"][0]["chart"]=json!(chart);
        command["edits"][0]["retained_picks"]=json!([corner+u*(4.*side),corner+v*(4.*side)]);
        let preview=exec(&mut r,d,3,json!({"type":"preview","owner":"user","base_revision":3,"edit":command}));
        assert_eq!(preview["ok"],true,"{preview}");
        let lease=&preview["result"]["reply"]["output"]["lease"];
        assert_eq!(rpc(&mut r,d,"read",json!({"expectedRevision":3,"chordTolerance":0.001,"entityId":"c","previewLease":lease}))["ok"],true);
        assert_eq!(checkpoint(&mut r,d,3),archive);
        assert_eq!(exec(&mut r,d,3,json!({"type":"commit_preview","lease":lease}))["revision"],4);
        let after=read(&mut r,d,4);
        for id in ["a","b"] { assert_eq!(owned_row(&after,id),owned_row(&before,id)); }
        assert_eq!(owned_row(&after,"c")["layer"],uid(10));
        let updated=checkpoint(&mut r,d,4);
        let fresh=KernelSessionV2::import_checkpoint_json("cold",&updated).unwrap();
        let ends=|id:&str| match fresh.entity(&EntityIdV2(id.into())) {
            Some(KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..})=>[*start,*end],
            _=>panic!("{id} is not an exact line"),
        };
        let (a,b)=(ends("a"),ends("b"));
        assert_eq!(a[keep],sources[0][keep]);
        assert_eq!(b[keep],sources[1][keep]);
        assert!(a[1-keep].distance(corner+u*(0.3*side))<1e-9);
        assert!(b[1-keep].distance(corner+v*side)<1e-9);
        assert_eq!(ends("c"),[a[1-keep],b[1-keep]]);
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":updated}))["revision"],4);
        assert_eq!(exec(&mut r,&cold,4,json!({"type":"undo"}))["revision"],5);
        let undone=read(&mut r,&cold,5);
        assert_eq!(undone["views"],before["views"]);
        assert_eq!(undone["documentGraph"],before["documentGraph"]);
        assert_eq!(exec(&mut r,&cold,5,json!({"type":"redo"}))["revision"],6);
        let redone=read(&mut r,&cold,6);
        assert_eq!(redone["views"],after["views"]);
        assert_eq!(redone["documentGraph"],after["documentGraph"]);
    }
}

#[test]
fn picked_chamfer_rejects_parallel_and_consumed_sides_atomically() {
    for (d,b,dist) in [
        ("parallel",[[-5.,1.],[5.,1.]],0.3),
        ("consumed",[[0.,-5.],[0.,5.]],6.),
        ("ambiguous",[[0.,-5.],[0.,5.]],0.3),
    ] {
        let mut r=KernelDocumentRegistryV2::default();
        setup(&mut r,d,[[-5.,0.],[5.,0.]],b);
        let before=checkpoint(&mut r,d,2);
        let mut command=cmd(Some(true),dist,1.);
        command["edits"][0]["retained_picks"]=json!([pt([if d=="ambiguous" {0.} else {-3.},0.]),pt(b[0])]);
        assert_eq!(exec(&mut r,d,2,json!({"type":"preview","owner":"user","base_revision":2,"edit":command}))["ok"],false);
        assert_eq!(exec(&mut r,d,2,command)["ok"],false);
        assert_eq!(checkpoint(&mut r,d,2),before);
    }
}
