use tomo_blueprint::{
    evaluator::brep_v2_bridge::{evaluate_exact_bake_pins, evaluate_exact_preview_batch,
        ExactBakePin, ExactOutputPin, ExactPreviewVisualValue},
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId, ShellKind, measure::measure, validate::validate,
    session::KernelSessionV2, command::{EntityIdV2, KernelCommandV2}};

fn n(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance { id: id.into(), kind: kind.into(), position: [0.; 2], label: None,
        params: p.iter().map(|(k,v)| ((*k).into(),v.clone())).collect() }
}
fn p(x:f64,y:f64,z:f64)->PinValue { PinValue::Vec3(Vec3::new(x,y,z)) }
fn f(x:f64)->PinValue { PinValue::Float(x) }
fn graph(source: NodeInstance, count: i64) -> BlueprintGraph {
    let mut nodes = vec![source,
        n("frames","nurbs.perp_frames",&[("count",PinValue::Int(count))]),
        n("box","solid.box",&[("width",f(1.)),("depth",f(1.)),("height",f(1.))]),
        n("copies","list.copy_to_points",&[])];
    let mut links = vec![("rail","curve","frames","curve"),("frames","points","copies","points"),
        ("box","geometry","copies","geometry")];
    for port in ["tangents","normals","binormals"] {
        nodes.push(n(port,"vector.display",&[]));
        links.push(("frames","points",port,"base"));
        links.push(("frames",port,port,"vector"));
    }
    BlueprintGraph { version:"1".into(),name:"native frame stations".into(),
        description:String::new(),nodes,
        wires:links.into_iter().map(|(a,x,b,y)| Wire {
            id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()
        }).collect() }
}
fn pin(node:&str,port:&str)->ExactOutputPin {
    ExactOutputPin {node:node.into(),port:port.into(),body:BodyId(format!("view:{node}:{port}"))}
}
fn check(graph:&BlueprintGraph, count:usize)->Vec<(Vec3,Vec3)> {
    let mut pins=vec![pin("copies","geometry"),pin("frames","points")];
    pins.extend(["tangents","normals","binormals"].map(|id| pin(id,"display")));
    let reply=evaluate_exact_preview_batch(graph,&pins).unwrap();
    assert!(reply.diagnostics.is_empty(),"{:?}",reply.diagnostics);
    assert_eq!(reply.bodies.len(),count);
    let at=|id:&str| &reply.visuals.iter().find(|v|v.pin.node==id).unwrap().value;
    let ExactPreviewVisualValue::Points(points)=at("frames") else{panic!("actual native points")};
    let arrows=|id:&str|{let ExactPreviewVisualValue::Vectors(value)=at(id) else{panic!("actual arrows")};value};
    assert_eq!(points.len(),count);
    let (ts,ns,bs)=(arrows("tangents"),arrows("normals"),arrows("binormals"));
    for group in [ts,ns,bs] {assert_eq!(group.len(),count);}
    let mut result=vec![];
    for i in 0..count{
        let center=points[i];
        let (t,n,b)=(ts[i].vector,ns[i].vector,bs[i].vector);
        assert!([ts[i].base,ns[i].base,bs[i].base].iter().all(|v|v.distance(center)<1e-10));
        assert!([t,n,b].iter().all(|v|(v.length()-1.).abs()<1e-10));
        assert!(t.dot(n).abs()<1e-10 && t.dot(b).abs()<1e-10 && n.dot(b).abs()<1e-10);
        assert!(t.cross(n).distance(b)<1e-10);
        let body=&reply.bodies[i];
        validate(body,1e-9).unwrap();
        assert_eq!(body.shells[0].kind,ShellKind::Outer);
        let measured=measure(body).unwrap();
        assert!(measured.centroid.distance(center)<1e-8,"{:?} vs {:?}",measured.centroid,center);
        assert!((measured.volume-1.).abs()<1e-8);
        result.push((center,t));
    }
    result
}
#[test]
fn three_line_stations_drive_exact_box_copies_and_unit_world_arrows() {
    let rail=n("rail","curve.line",&[("start",p(0.,0.,0.)),("end",p(0.,0.,4.))]);
    let graph=graph(rail,3);
    let actual=check(&graph,3);
    for (i,(origin,tangent)) in actual.iter().enumerate() {
        assert!(origin.distance(Vec3::new(0.,0.,2.*i as f64))<1e-10);
        assert!(tangent.distance(Vec3::unit_z())<1e-10);
    }
    let restored:BlueprintGraph=serde_json::from_str(&serde_json::to_string(&graph).unwrap()).unwrap();
    assert_eq!(check(&restored,3),actual);
    let ids:Vec<_>=(0..3).map(|i|BodyId(format!("bake:{i}"))).collect();
    let pins:Vec<_>=ids.iter().enumerate().map(|(i,id)| ExactBakePin {
        node:"copies",port:"geometry",body:id,item:Some(i)
    }).collect();
    let bodies=evaluate_exact_bake_pins(&restored,&pins).unwrap();
    let mut session=KernelSessionV2::new("frame-copy").unwrap();
    session.import_bodies_atomic_at(0,bodies.clone()).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("frame-copy-cold",&session.export_checkpoint_json().unwrap()).unwrap();
    for (id,body) in ids.iter().zip(&bodies){assert_eq!(cold.body(&EntityIdV2::from(id)).unwrap(),body);}
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.entities().count(),3);
}
#[test]
fn rational_arc_stations_follow_exact_circle_and_parameter_count() {
    let rail=n("rail","curve.arc",&[("center",p(0.,0.,2.)),("radius",f(4.)),
        ("start_deg",f(0.)),("end_deg",f(90.))]);
    for count in [3,5] {
        let graph=graph(rail.clone(),count);
        let actual=check(&graph,count as usize);
        let root=2f64.sqrt()*2.;
        assert!(actual[0].0.distance(Vec3::new(4.,0.,2.))<1e-10);
        assert!(actual[count as usize/2].0.distance(Vec3::new(root,root,2.))<1e-10);
        assert!(actual.last().unwrap().0.distance(Vec3::new(0.,4.,2.))<1e-10);
        for (origin,tangent) in actual {
            let radius=origin-Vec3::new(0.,0.,2.);
            assert!((radius.length()-4.).abs()<1e-10);
            assert!(Vec3::unit_z().cross(radius.normalize()).distance(tangent)<1e-10);
        }
    }
}
