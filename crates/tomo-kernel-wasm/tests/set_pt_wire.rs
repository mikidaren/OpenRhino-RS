use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn p(x: f64, y: f64, z: f64) -> Value { json!({"x":x,"y":y,"z":z}) }
fn frame() -> Value { json!({"origin":p(100.,-200.,40.),"x_axis":p(0.6,0.8,0.),"y_axis":p(-0.48,0.36,0.8),"normal":p(0.64,-0.48,0.6)}) }
fn call(reg: &mut KernelDocumentRegistryV2, doc: &str, mut rq: Value) -> Value {
    rq["protocolVersion"]=json!(2);
    rq["documentId"]=json!(doc);
    let raw=rq.to_string();
    let reply=run_session_command_v2(reg,&raw);
    if std::env::var_os("TOMO_SET_PT_WITNESS").is_some() { println!("SET_PT_WIRE {}",json!([raw,reply])); }
    let r: Value=serde_json::from_str(&reply).unwrap();
    assert_eq!(r["ok"],true,"{r}");
    r
}
fn exec(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, cmd: Value) -> Value {
    call(reg,doc,json!({"op":"execute","expectedRevision":rev,"command":cmd}))
}
fn checkpoint(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    call(reg,doc,json!({"op":"checkpoint","expectedRevision":rev}))["result"]["archive"].as_str().unwrap().into()
}
fn read(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(reg,doc,json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
}

#[test]
fn set_pt_in_tilted_cplane_uses_same_preview_and_commit_for_weighted_curve_and_point() {
    let mut reg=KernelDocumentRegistryV2::default();
    let doc="set-pt-cplane";
    call(&mut reg,doc,json!({"op":"open"}));
    let knots=json!([2.,2.,2.,2.,4.,7.,7.,7.,7.]);
    let controls=json!([[100.,-200.,43.,1.],[97.,-197.,44.,0.5],[101.,-191.,42.,2.],
        [105.,-191.,46.,1.5],[105.,-196.,43.,1.]]);
    exec(&mut reg,doc,0,json!({"type":"nurbs_curve","id":"rail","degree":3,"knots":knots,"controls":controls,"closed":false}));
    exec(&mut reg,doc,1,json!({"type":"point","id":"datum","point":p(99.,-195.,48.)}));
    let before=checkpoint(&mut reg,doc,2);
    let baseline=read(&mut reg,doc,2);
    let target=p(103.,-195.,45.);
    let edit=json!({"type":"transform_batch","targets":[{"kind":"entity","id":"rail"},{"kind":"entity","id":"datum"}],
        "transform":{"kind":"set_pt_in_frame","axes":[true,false,true],"world_point":target,"frame":frame()}});
    let preview=exec(&mut reg,doc,2,json!({"type":"preview","owner":"set-pt","base_revision":2,"edit":edit}));
    let lease=&preview["result"]["reply"]["output"]["lease"];
    let ghost=call(&mut reg,doc,json!({"op":"read","expectedRevision":2,"previewLease":lease,"entityIds":["rail","datum"],"chordTolerance":0.001}));
    let views=ghost["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    assert!(views.iter().all(|v|v["display"]["status"]=="ready"));
    assert_eq!(read(&mut reg,doc,2),baseline);
    assert_eq!(checkpoint(&mut reg,doc,2),before);
    assert_eq!(exec(&mut reg,doc,2,json!({"type":"commit_preview","lease":lease}))["revision"],3);
    let committed=read(&mut reg,doc,3);
    assert_eq!(committed["undoDepth"],3);
    assert!(views.iter().all(|v|committed["views"].as_array().unwrap().contains(v)));
    let saved=checkpoint(&mut reg,doc,3);
    let archive: Value=serde_json::from_str(&saved).unwrap();
    let after=archive["snapshots"].as_array().unwrap().iter().rev().find(|e|e["id"]=="rail").unwrap();
    assert_eq!(after["degree"],3);
    assert_eq!(after["knots"],knots);
    assert_eq!(after["closed"],false);
    let check=|b:&Value,a:&Value|{
        let get=|v:&Value,i:usize|v[i].as_f64().unwrap();
        let dot=|v:&Value,x:f64,y:f64,z:f64|(get(v,0)-100.)*x+(get(v,1)+200.)*y+(get(v,2)-40.)*z;
        assert!((dot(a,0.6,0.8,0.)-5.8).abs()<1e-12);
        assert!((dot(a,0.64,-0.48,0.6)-2.52).abs()<1e-12);
        assert!((dot(a,-0.48,0.36,0.8)-dot(b,-0.48,0.36,0.8)).abs()<1e-12);
    };
    for (b,a) in controls.as_array().unwrap().iter().zip(after["controls"].as_array().unwrap()) {
        check(b,a); assert_eq!(b[3],a[3]);
    }
    let datum=archive["snapshots"].as_array().unwrap().iter().rev().find(|e|e["id"]=="datum").unwrap();
    check(&json!([99.,-195.,48.]),&datum["point"]);
    let cold="set-pt-cold";
    call(&mut reg,cold,json!({"op":"stage_open","archive":saved}));
    exec(&mut reg,cold,3,json!({"type":"undo"}));
    assert_eq!(read(&mut reg,cold,4)["views"],baseline["views"]);
    exec(&mut reg,cold,4,json!({"type":"redo"}));
    assert_eq!(read(&mut reg,cold,5)["views"],committed["views"]);
}

#[test]
fn set_pt_world_conic_projects_exact_rational_support_and_point_accepts_xyz() {
    let mut reg=KernelDocumentRegistryV2::default();
    let doc="set-pt-world";
    call(&mut reg,doc,json!({"op":"open"}));
    let local=frame();
    exec(&mut reg,doc,0,json!({"type":"circle","id":"circle","placement":local,"radius":4.}));
    exec(&mut reg,doc,1,json!({"type":"point","id":"datum","point":p(1.,2.,3.)}));
    let edit=|id:&str,axes:[bool;3],world_point:Value|json!({"type":"transform_batch","targets":[{"kind":"entity","id":id}],
        "transform":{"kind":"set_pt","axes":axes,"world_point":world_point}});
    let circle=edit("circle",[false,false,true],p(0.,0.,20.));
    let draft=exec(&mut reg,doc,2,json!({"type":"preview","owner":"set-pt","base_revision":2,"edit":circle}));
    let lease=&draft["result"]["reply"]["output"]["lease"];
    let view=call(&mut reg,doc,json!({"op":"read","expectedRevision":2,"previewLease":lease,"entityId":"circle","chordTolerance":0.001}));
    assert_eq!(view["result"]["views"][0]["display"]["status"],"ready");
    exec(&mut reg,doc,2,json!({"type":"commit_preview","lease":lease}));
    exec(&mut reg,doc,3,edit("datum",[true;3],p(5.,6.,7.)));
    let archive: Value=serde_json::from_str(&checkpoint(&mut reg,doc,4)).unwrap();
    let after=|id|archive["snapshots"].as_array().unwrap().iter().rev().find(|e|e["id"]==id).unwrap();
    let circle=after("circle");
    assert_eq!(circle["kind"],"nurbs_curve");
    assert_eq!(circle["closed"],true);
    assert_eq!(circle["degree"],2);
    assert_eq!(circle["controls"][1][3],std::f64::consts::FRAC_1_SQRT_2);
    assert!(circle["controls"].as_array().unwrap().iter().all(|p|p[2]==20.));
    assert_eq!(after("datum")["point"],json!([5.,6.,7.]));
}
