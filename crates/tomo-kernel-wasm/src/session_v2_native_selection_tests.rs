use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{BodyId,RigidPlacement,sweep_extrude::{PlanarProfile,ProfileSegment,create_planar_srf}};
fn rpc(registry:&mut KernelDocumentRegistryV2,request:Value)->Value{
    let reply:Value=serde_json::from_str(&run_session_command_v2(registry,&request.to_string())).unwrap();
    assert_eq!(reply["ok"],true,"{reply}");
    reply["result"].clone()
}
fn xyz(x:f64,y:f64,z:f64)->Value {json!({"x":x,"y":y,"z":z})}
#[test]
fn native_selection_metadata_uses_authoritative_surface_and_curve_classes() {
    let mut registry=KernelDocumentRegistryV2::default();
    rpc(&mut registry,json!({"protocolVersion":2,"documentId":"classify","op":"open"}));
    let ps=[[0.,0.],[4.,0.],[4.,3.],[0.,3.]];
    let sheet=create_planar_srf(BodyId("sheet".into()),&PlanarProfile{frame:Plane::xy(),
        outer:(0..4).map(|i|ProfileSegment::Line{start:ps[i],end:ps[(i+1)%4]}).collect(),holes:vec![]},1e-9).unwrap();
    let placement=RigidPlacement::try_from(Plane::xy()).unwrap();
    let commands=[
        json!({"type":"import_brep","archive":serde_json::to_string(&sheet).unwrap()}),
        json!({"type":"box","id":"box","placement":placement,"width":2.,"depth":2.,"height":3.}),
        json!({"type":"line","id":"line","start":xyz(0.,0.,0.),"end":xyz(2.,1.,0.)}),
        json!({"type":"polyline","id":"open-polyline","points":[xyz(0.,0.,0.),xyz(2.,0.,0.),xyz(2.,3.,0.)],"closed":false}),
        json!({"type":"polyline","id":"closed-polyline","points":[xyz(0.,0.,0.),xyz(2.,0.,0.),xyz(2.,3.,0.)],"closed":true}),
        json!({"type":"circle","id":"circle","placement":placement,"radius":3.}),
        json!({"type":"arc","id":"arc","placement":placement,"radius":3.,"angles":{"min":0.,"max":1.5}}),
        json!({"type":"nurbs_curve","id":"smooth","degree":2,"knots":[0.,0.,0.,1.,1.,1.],
            "controls":[[0.,0.,0.,1.],[1.,2.,0.,1.],[4.,0.,0.,1.]],"closed":false}),
    ];
    let revision=commands.len() as u64;
    for (i,command) in commands.into_iter().enumerate(){
        rpc(&mut registry,json!({"protocolVersion":2,"documentId":"classify","op":"execute","expectedRevision":i,"command":command}));
    }
    let expectations=[
        ("sheet",json!({"kind":"surface","faceCount":1})),
        ("box",json!({"kind":"polysurface","faceCount":6})),
        ("line",json!({"kind":"line","closed":false})),
        ("open-polyline",json!({"kind":"polyline","closed":false})),
        ("closed-polyline",json!({"kind":"polyline","closed":true})),
        ("circle",json!({"kind":"circle","closed":true})),
        ("arc",json!({"kind":"arc","closed":false})),
        ("smooth",json!({"kind":"nurbs","closed":false})),
    ];
    for tolerance in [0.001,0.05] {
        let r=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"classify","op":"read","expectedRevision":revision,"chordTolerance":tolerance}));
        let rows=r["views"].as_array().unwrap();
        assert_eq!(rows.len(),expectations.len());
        for (id,expected) in &expectations {
            let row=rows.iter().find(|r|r["entityId"]==*id).unwrap();
            assert_eq!(row["display"]["status"],"ready","{id}: {row}");
            assert_eq!(&row["nativeSelection"],expected,"{id}");
            assert!(row["display"].get("nativeSelection").is_none(),"legacy display shape must be unchanged");
        }
    }
    let page=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"classify","op":"read_display_page","expectedRevision":revision,
        "chordTolerance":0.001,"entityIds":["sheet","smooth"],"definitionObjectIds":[]}));
    assert_eq!(page["views"][0]["nativeSelection"],expectations[0].1);
    assert_eq!(page["views"][1]["nativeSelection"],expectations[7].1);
}
