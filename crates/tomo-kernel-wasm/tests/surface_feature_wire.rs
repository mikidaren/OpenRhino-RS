use serde_json::{json,Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::ShellKind;
fn rpc(registry:&mut KernelDocumentRegistryV2, id:&str, op:&str, fields:Value)->Value {
    let mut row=json!({"protocolVersion":2,"documentId":id,"op":op});
    row.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let input=row.to_string();
    let output=run_session_command_v2(registry,&input);
    println!("SURFACE_WIRE {}",json!([input,output]));
    serde_json::from_str(&output).unwrap()
}
fn line(registry:&mut KernelDocumentRegistryV2,rev:u64,id:&str,start:[f64;3],end:[f64;3]){
    let xyz=|[x,y,z]:[f64;3]|json!({"x":x,"y":y,"z":z});
    assert_eq!(rpc(registry,"scene","execute",json!({"expectedRevision":rev,"command":{
        "type":"line","id":id,"start":xyz(start),"end":xyz(end)
    }}))["revision"],rev+1);
}
#[test]
fn exact_surface_features_prepare_from_live_curve_ids_without_writing_history(){
    let mut r=KernelDocumentRegistryV2::default();
    rpc(&mut r,"scene","open",json!({}));
    line(&mut r,0,"profile",[1.,0.,0.],[2.,0.,2.]);
    line(&mut r,1,"rail_a",[1.,0.,0.],[1.,3.,0.]);
    line(&mut r,2,"rail_b",[2.,0.,2.],[2.,3.,2.]);
    line(&mut r,3,"rail_bad",[2.,0.,2.125],[2.,3.,2.125]);
    let snapshot=|r:&mut KernelDocumentRegistryV2,rev|rpc(r,"scene","checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].clone();
    let before=snapshot(&mut r,4);
    let mut rev=4;
    for (feature,id,kind) in [
        (json!({"type":"revolve","bodyId":"revolved","profile":"profile","origin":{"x":0,"y":0,"z":0},"axis":{"x":0,"y":0,"z":1},"radians":std::f64::consts::FRAC_PI_2}),"revolved","revolve"),
        (json!({"type":"sweep1","bodyId":"swept","profile":"profile","rail":"rail_a"}),"swept","sweep1"),
        (json!({"type":"sweep2","bodyId":"ribbon","profile":"profile","railA":"rail_a","railB":"rail_b"}),"ribbon","sweep2"),
    ]{
        let before=snapshot(&mut r,rev);
        assert_eq!(rpc(&mut r,"scene","prepare_surface_feature",json!({"expectedRevision":rev-1,"feature":feature}))["error"]["code"],"staleRevision");
        let prepared=rpc(&mut r,"scene","prepare_surface_feature",json!({"expectedRevision":rev,"feature":feature}));
        assert_eq!(prepared["ok"],true,"{prepared}");
        assert_eq!(prepared["revision"],rev);
        assert_eq!(snapshot(&mut r,rev),before);
        let cmd=prepared["result"]["command"].clone();
        assert_eq!(cmd["type"],kind);
        assert_eq!(cmd["id"],id);
        assert!(cmd.get("archive").is_none());
        let staged=rpc(&mut r,"scene","execute",json!({"expectedRevision":rev,"command":{
            "type":"preview","owner":"real-surface-preview","base_revision":rev,"edit":cmd
        }}));
        assert_eq!(staged["revision"],rev,"{staged}");
        let lease=staged["result"]["reply"]["output"]["lease"].clone();
        assert!(lease.is_object(),"{staged}");
        assert_eq!(snapshot(&mut r,rev),before);
        assert_eq!(rpc(&mut r,"scene","execute",json!({"expectedRevision":rev,"command":{
            "type":"commit_preview","lease":lease}}))["revision"],rev+1);
        rev+=1;
        for schema in ["ap214","ap242"] {
            let step=rpc(&mut r,"scene","execute",json!({"expectedRevision":rev,"command":{
                "type":"export_step","entity":id,"schema":schema}}));
            assert_eq!(step["revision"],rev);
            if kind=="revolve" {
                assert_eq!(step["error"]["code"],"geometryRejected");
                assert!(step["error"]["message"].as_str().unwrap().contains("quadratic meridian"));
            } else {
                assert!(step["result"]["reply"]["output"]["text"].as_str().is_some_and(|s|s.starts_with("ISO-10303-21;")),"{step}");
            }
        }
    }
    let changed=snapshot(&mut r,rev);
    let gap=rpc(&mut r,"scene","prepare_surface_feature",json!({"expectedRevision":rev,
        "feature":{"type":"sweep2","bodyId":"never-created","profile":"profile","railA":"rail_a","railB":"rail_bad"}}));
    assert_eq!(gap["ok"],true,"{gap}");
    let refused=rpc(&mut r,"scene","execute",json!({"expectedRevision":rev,"command":gap["result"]["command"]}));
    assert_eq!(refused["error"]["code"],"geometryRejected","{refused}");
    assert_eq!(snapshot(&mut r,rev),changed);
    assert_ne!(changed,before);
    for _ in 0..3 {
        assert_eq!(rpc(&mut r,"scene","execute",json!({"expectedRevision":rev,"command":{"type":"undo"}}))["revision"],rev+1);
        rev+=1;
    }
    let view=rpc(&mut r,"scene","read",json!({"expectedRevision":rev,"chordTolerance":0.01}));
    assert_eq!(view["result"]["views"].as_array().unwrap().len(),4);
    assert_eq!(view["result"]["redoDepth"],3);
}

#[test]
fn rational_revolve_preserves_meridian_and_dual_step_from_cold_source() {
    use tomo_geom::Vec3;
    use tomo_nurbs::{ControlPoint,NurbsCurve};
    use tomo_nurbs::brep::v2::{
        Curve3D,command::{EntityIdV2,KernelEntityV2},session::KernelSessionV2,step_io::read_step,
    };
    let profile=NurbsCurve::new(2,vec![2.,2.,2.,6.,6.,6.],vec![
        ControlPoint::new(Vec3::new(2.25,0.,0.),1.),
        ControlPoint::new(Vec3::new(3.125,0.,1.25),0.75),
        ControlPoint::new(Vec3::new(2.625,0.,3.5),1.),
    ],false).unwrap();
    let mut base=KernelSessionV2::new("meridian-writer").unwrap();
    base.import_entities_atomic_at(0,vec![KernelEntityV2::Curve {
        id: EntityIdV2("meridian".into()),
        curve: Curve3D::NurbsCurve{curve:profile},
    }]).unwrap();
    let mut r=KernelDocumentRegistryV2::default();
    let a=base.export_checkpoint_json().unwrap();
    assert_eq!(rpc(&mut r,"cold-meridian","stage_open",json!({"archive":a}))["revision"],1);
    let p=rpc(&mut r,"cold-meridian","prepare_surface_feature",json!({"expectedRevision":1,"feature":{
        "type":"revolve","bodyId":"revolved-rational","profile":"meridian","radians":std::f64::consts::FRAC_PI_2,
        "origin":{"x":0,"y":0,"z":0},"axis":{"x":0,"y":0,"z":1},
    }}));
    assert_eq!(p["ok"],true,"{p}");
    assert_eq!(p["result"]["command"]["type"],"revolve");
    assert_eq!(rpc(&mut r,"cold-meridian","execute",json!({"expectedRevision":1,"command":p["result"]["command"]}))["revision"],2);
    for schema in ["ap214","ap242"] {
        let step=rpc(&mut r,"cold-meridian","execute",json!({"expectedRevision":2,
            "command":{"type":"export_step","entity":"revolved-rational","schema":schema}}));
        assert_eq!(step["ok"],true,"{step}");
        let body=read_step(step["result"]["reply"]["output"]["text"].as_str().unwrap()).unwrap();
        assert_eq!(body.shells[0].kind,ShellKind::Open);
        assert_eq!(body.faces.len(),1);
        assert!(body.edges.iter().any(|e|matches!(&e.curve,Curve3D::NurbsCurve{curve}
          if curve.degree==2&&curve.knots==[2.,2.,2.,6.,6.,6.]&&curve.control_points[1].weight==0.75)));
    }
}

#[test]
fn interactive_curve_creation_wire_is_read_only_then_atomic() {
    use tomo_geom::Plane;
    let mut r=KernelDocumentRegistryV2::default();
    rpc(&mut r,"curve","open",json!({}));
    assert_eq!(rpc(&mut r,"curve","execute",json!({"expectedRevision":0,
        "command":{"type":"line","id":"source","start":{"x":3,"y":5,"z":0},"end":{"x":7,"y":5,"z":0}}
    }))["revision"],1);
    let snapshot=|r:&mut KernelDocumentRegistryV2,rev|rpc(r,"curve","checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].clone();
    let initial=snapshot(&mut r,1);
    for (rev,feature,kind) in [
        (1,json!({"type":"offset_curve","bodyId":"new-offset","profile":"source","frame":Plane::xy(),
            "sidePoint":{"x":4,"y":2,"z":0},"distance":2}),"line"),
        (3,json!({"type":"extrude_curve","bodyId":"new-surface","profile":"source","frame":Plane::xy(),
            "distance":-2}),"sweep1"),
    ]{
        let rejected=rpc(&mut r,"curve","prepare_surface_feature",json!({"expectedRevision":rev-1,"feature":feature}));
        assert_eq!(rejected["error"]["code"],"staleRevision");
        let before=snapshot(&mut r,rev);
        let result=rpc(&mut r,"curve","prepare_surface_feature",json!({"expectedRevision":rev,"feature":feature}));
        assert_eq!(result["ok"],true,"{result}");
        assert_eq!(result["revision"],rev);assert_eq!(snapshot(&mut r,rev),before);
        let command=result["result"]["command"].clone();
        assert_eq!(command["type"],kind);
        assert_eq!(command["id"],feature["bodyId"]);
        let after=rpc(&mut r,"curve","execute",json!({"expectedRevision":rev,"command":command}));
        assert_eq!(after["revision"],rev+1,"{after}");
        let view=rpc(&mut r,"curve","read",json!({"expectedRevision":rev+1,"chordTolerance":0.01}));
        assert_eq!(view["result"]["undoDepth"],2);
        assert_eq!(view["result"]["views"].as_array().unwrap().len(),2);
        let undo=rpc(&mut r,"curve","execute",json!({"expectedRevision":rev+1,"command":{"type":"undo"}}));
        assert_eq!(undo["revision"],rev+2,"{undo}");
        let restored=rpc(&mut r,"curve","read",json!({"expectedRevision":rev+2,"chordTolerance":0.01}));
        assert_eq!(restored["result"]["views"].as_array().unwrap().len(),1);
        assert_eq!(restored["result"]["views"][0]["entityId"],"source");
    }
    assert!(initial.is_object()||initial.is_string());
}
