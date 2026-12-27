//! A capped Offset has one exact closed output and a one-row preview.
use serde_json::{json,Value};
use tomo_geom::{Plane,Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{command::{EntityIdV2,KernelEntityV2},session::KernelSessionV2,Curve3D};

const WALLS:&str="00000000-0000-4000-8000-000000000010";
const ROW:&str="00000000-0000-4000-8000-000000000011";

fn rpc(r:&mut KernelDocumentRegistryV2,doc:&str,mut request:Value)->Value {
    request["documentId"]=json!(doc);
    request["protocolVersion"]=json!(2);
    let raw=request.to_string();
    let response=run_session_command_v2(r,&raw);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}",json!([raw,response]));
    }
    serde_json::from_str(&response).unwrap()
}
fn execute(command:Value,rev:u64)->Value {json!({"op":"execute","expectedRevision":rev,"command":command})}
fn checkpoint(rev:u64)->Value {json!({"op":"checkpoint","expectedRevision":rev})}
fn read(rev:u64)->Value {json!({"op":"read","expectedRevision":rev,"chordTolerance":0.01})}
fn archive(reply:&Value)->&str {reply["result"]["archive"].as_str().unwrap()}
fn tilted()->Plane {
    Plane {origin:Vec3::new(16.,-8.,4.),x_axis:Vec3::new(0.6,0.8,0.),
        y_axis:Vec3::new(-0.48,0.36,0.8),normal:Vec3::new(0.64,-0.48,0.6)}
}

#[test]
fn tilted_line_arc_and_polyline_caps_preview_and_cold_reopen_as_one_closed_curve() {
    let plane=tilted();
    let p=|x,y|plane.point_at(x,y);
    let geometry=[
        json!({"type":"line","id":"source","start":p(0.,0.),"end":p(6.,8.)}),
        json!({"type":"arc","id":"source","placement":plane,"radius":7.,"angles":{"min":0.35,"max":2.2}}),
        json!({"type":"polyline","id":"source","points":[p(0.,0.),p(5.,2.),p(8.,9.)],"closed":false}),
    ];
    for (i,source) in geometry.into_iter().enumerate() {
        for cap in ["flat","round"] {
            let doc=format!("cap-{i}-{cap}");
            let mut r=KernelDocumentRegistryV2::default();
            let mut q=|request|rpc(&mut r,&doc,request);
            assert_eq!(q(json!({"op":"open"}))["ok"],true);
            assert_eq!(q(execute(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
                "id":WALLS,"name":"Walls","parent":null,"material":null,"color":[0,0,0,0],
                "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
            }}}),0))["ok"],true);
            let made=q(execute(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
                "layer":WALLS,"object_id":ROW,"geometry":source
            }}}),1));
            assert_eq!(made["ok"],true,"{made}");
            let before=q(checkpoint(2));
            let command=|pick|json!({"type":"curve_edit","edits":[{"operation":"offset_picked",
                "curve":"source","chart":plane,"distance":1.,"cap":cap,"corner":"round",
                "pick":pick,"output_prefix":"capped"}]});
            let first=q(execute(json!({"type":"preview","owner":"cap","base_revision":2,
                "edit":command([2.,5.])}),2));
            assert_eq!(first["ok"],true,"{first}");
            let out=&first["result"]["reply"]["output"];
            assert_eq!(out["change"]["upserted"],json!(["capped:1"]));
            assert_eq!(out["change"]["removed"],json!([]));
            let lease=&out["lease"];
            let ghost=q(json!({"op":"read","expectedRevision":2,"entityId":"capped:1",
                "previewLease":lease,"chordTolerance":0.01}));
            assert_eq!(ghost["result"]["views"][0]["display"]["status"],"ready","{ghost}");
            assert_eq!(q(checkpoint(2)),before);
            assert_eq!(q(execute(json!({"type":"cancel_preview","lease":lease}),2))["ok"],true);
            // Opposite or different side picks cannot reorder a fixed-width outline.
            let committed=q(execute(command([-2.,-5.]),2));
            assert_eq!(committed["revision"],3,"{committed}");
            let after=q(read(3));
            let permanent=after["result"]["views"].as_array().unwrap().iter()
                .find(|v|v["entityId"]=="capped:1").unwrap();
            assert_eq!(*permanent,ghost["result"]["views"][0]);
            let layers=after["result"]["documentGraph"]["objects"].as_array().unwrap();
            assert_eq!(layers.len(),2);
            assert!(layers.iter().all(|r|r["layer"]==WALLS));
            assert!(layers.iter().any(|r|r["id"]==ROW && r["entityId"]=="source"));
            let saved=q(checkpoint(3));
            let original=KernelSessionV2::import_checkpoint_json("cap-before",archive(&before)).unwrap();
            let cold=KernelSessionV2::import_checkpoint_json("cap-after",archive(&saved)).unwrap();
            let input=EntityIdV2("source".into());
            assert_eq!(cold.entity(&input),original.entity(&input));
            let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=cold.entity(&EntityIdV2("capped:1".into()))
            else {panic!("missing closed native cap")};
            assert!(curve.closed);
            assert_eq!(curve.control_points[0].pos,curve.control_points.last().unwrap().pos);
            assert!(curve.control_points.iter().all(|v|(v.pos-plane.origin).dot(plane.normal).abs()<1e-9));
            assert_eq!(curve.degree,if cap=="flat"&&i==0 {1}else{2});
            let fresh=format!("{doc}-cold");
            assert_eq!(rpc(&mut r,&fresh,json!({"op":"stage_open","archive":archive(&saved)}))["revision"],3);
            assert_eq!(rpc(&mut r,&fresh,execute(json!({"type":"undo"}),3))["revision"],4);
            assert_eq!(rpc(&mut r,&fresh,read(4))["result"]["views"].as_array().unwrap().len(),1);
            assert_eq!(rpc(&mut r,&fresh,execute(json!({"type":"redo"}),4))["revision"],5);
            let redo=rpc(&mut r,&fresh,read(5));
            assert_eq!(redo["result"]["views"],after["result"]["views"]);
            assert_eq!(redo["result"]["documentGraph"],after["result"]["documentGraph"]);
        }
    }
}
