use super::*;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{measure::volume_centroid, migrate::decode_v2_json, session::KernelSessionV2};

fn request() -> Value {
    let rim = [[0.,0.],[8.,0.],[8.,6.],[0.,6.]];
    let outer = (0..4).map(|i| json!({"type":"line","start":rim[i],"end":rim[(i+1)%4]})).collect::<Vec<_>>();
    let holes = [[2.,2.],[6.,4.]].map(|center| vec![json!({
        "type":"arc","center":center,"radius":0.5,"startAngle":0.,"sweepAngle":-std::f64::consts::TAU
    })]);
    json!({"bodyId":"two-arc-voids","frame":{"origin":[0.,0.,0.],"xAxis":[1.,0.,0.],"yAxis":[0.,1.,0.],"normal":[0.,0.,1.]},"outer":outer,"holes":holes,"displacement":[0.,0.,3.]})
}

#[test]
fn exact_two_signed_arc_holes_import_as_one_undoable_body() {
    let command=prepare_profile_extrusion_v2(&request().to_string()).unwrap();
    let KernelCommandV2::ImportBrep{archive}=&command else { panic!("expected one import command") };
    let body=decode_v2_json(archive).unwrap();
    let volume=volume_centroid(&body,1e-9).unwrap().volume;
    assert!((volume-(48.-0.5*std::f64::consts::PI)*3.).abs()<1e-7, "{volume}");
    let mut s=KernelSessionV2::new("profile-test").unwrap();
    s.execute_at(0,command.clone()).unwrap();
    assert!(s.execute_at(0,command).is_err());
    assert_eq!(s.revision(),1);
    s.execute_at(1,KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.revision(),2);
}

#[test]
fn sampled_arcs_and_unknown_fields_are_refused() {
    let mut r=request();
    r["holes"][0][0]=json!({"type":"arc","points":[[1.,0.],[0.,1.]]});
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
    let mut r=request();
    r["frame"]["junk"]=json!(1);
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
}

#[test]
fn tangent_vector_and_overlapping_holes_are_refused() {
    let mut r=request();
    r["displacement"]=json!([3.,0.,0.]);
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
    let mut r=request();
    r["holes"][1][0]["center"]=json!([2.,2.]);
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
}
