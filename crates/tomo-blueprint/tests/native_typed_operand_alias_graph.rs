// A typed B-Rep spelling of an already native operand must preserve the
// existing physical member order and topology, not select a new geometry path.
use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin,
        ExactOutputPin, ExactPreviewBatch, ExactPreviewVisualValue,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2}, session::KernelSessionV2, BodyId, ShellKind,
};

fn n(id: &str, kind: &str, values: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(), kind: kind.into(), position: [0.; 2], label: None,
        params: values.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
    }
}
fn f(v: f64) -> PinValue { PinValue::Float(v) }
fn i(v: i64) -> PinValue { PinValue::Int(v) }
fn v(x: f64, y: f64, z: f64) -> PinValue { PinValue::Vec3(Vec3::new(x,y,z)) }
fn copies() -> PinValue {
    PinValue::Vec3List(vec![Vec3::zero(), Vec3::new(1.,2.,3.)])
}
fn w(a: &str, ap: &str, b: &str, bp: &str) -> Wire {
    Wire { id: format!("{a}.{ap}/{b}.{bp}"), from_node: a.into(), from_pin: ap.into(),
        to_node: b.into(), to_pin: bp.into() }
}
fn graph(nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
    BlueprintGraph { version: "1".into(), name: "Native operand aliases".into(),
        description: String::new(), nodes, wires }
}
fn scalar(source: &str, op: NodeInstance, port: &str) -> BlueprintGraph {
    let mut nodes = if source == "nurbs.extrude" {
        vec![n("profile","curve.rectangle",&[("width",f(2.)),("depth",f(3.)),("center",v(2.,0.,0.))]),
            n("src",source,&[("direction",v(0.,0.,2.))])]
    } else {
        vec![n("src",source,&[("radius",f(1.)),("height",f(3.)),("base",v(1.,0.,0.))])]
    };
    let mut wires = if source == "nurbs.extrude" { vec![w("profile","curve","src","curve")] } else { vec![] };
    nodes.push(op);
    wires.push(w("src",port,"op","geometry"));
    graph(nodes,wires)
}
fn diagrid(op: NodeInstance, port: &str) -> BlueprintGraph {
    graph(vec![
        n("profile","curve.polyline",&[("points_json",PinValue::String("[[4,0,0],[3.8,0,2],[3,0,4]]".into())),("closed",PinValue::Bool(false))]),
        n("revolve","nurbs.revolve",&[]),
        n("panel","panel.diagrid_brep",&[("u_divs",i(2)),("v_divs",i(8))]),op,
    ], vec![w("profile","curve","revolve","curve"), w("revolve","brep","panel","brep"),
        w("panel",port,"op","geometry")])
}
fn single(graph: &BlueprintGraph, port: &str) -> ExactPreviewBatch {
    evaluate_exact_preview_batch(graph,&[ExactOutputPin{node:"op".into(),port:port.into(),body:BodyId("result".into())}]).unwrap()
}
fn checked(g: &BlueprintGraph, count: usize) -> ExactPreviewBatch {
    let p=single(g,"geometry");
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    assert_eq!(p.bodies.len(),count);
    p
}
fn same_bodies(legacy: &BlueprintGraph, typed: &BlueprintGraph, count: usize) {
    let a=checked(legacy,count); let b=checked(typed,count);
    assert_eq!(b.bodies,a.bodies,"native bodies, including topology IDs, must be identical");
    assert_eq!(b.groups.len(),a.groups.len());
    for (x,y) in b.groups.iter().zip(&a.groups) {
        assert_eq!(x.members,y.members);
        assert_eq!(serde_json::to_value(&x.branches).unwrap(),serde_json::to_value(&y.branches).unwrap());
    }
}
#[test]
fn certified_scalar_brep_can_feed_existing_native_transform_array_and_edit_paths() {
    for (source, op, count) in [
        ("nurbs.cylinder",n("op","transform.rotate_z",&[("angle_deg",f(30.))]),1),
        ("nurbs.cylinder",n("op","transform.rotate_axis",&[("axis",v(0.,1.,0.)),("angle_deg",f(90.))]),1),
        ("nurbs.cylinder",n("op","transform.scale",&[("factor",v(1.25,1.25,1.25))]),1),
        ("nurbs.cylinder",n("op","transform.scale_xyz",&[("sx",f(1.25)),("sy",f(1.25)),("sz",f(1.25))]),1),
        ("nurbs.extrude",n("op","transform.mirror",&[("normal",v(1.,0.,0.))]),1),
        ("nurbs.cylinder",n("op","transform.linear_array",&[("count",i(2)),("step",v(4.,0.,0.))]),2),
        ("nurbs.cylinder",n("op","transform.polar_array",&[("count",i(2)),("total_angle_deg",f(180.))]),2),
        ("nurbs.cylinder",n("op","transform.rectangular_array",&[("count_x",i(2)),("count_y",i(2)),("count_z",i(1)),("step_x",v(4.,0.,0.)),("step_y",v(0.,4.,0.))]),4),
        ("nurbs.cylinder",n("op","list.copy_to_points",&[("points",copies())]),2),
        ("nurbs.cylinder",n("op","list.array_2d",&[("count_x",i(2)),("count_y",i(2)),("step_x",f(4.)),("step_y",f(4.)),("merge",PinValue::Bool(true))]),4),
        ("nurbs.cylinder",n("op","solid.offset",&[("signed_distance",f(0.125))]),1),
        ("nurbs.extrude",n("op","solid.shell",&[("thickness",f(0.125))]),1),
        ("nurbs.extrude",n("op","solid.cap_holes",&[]),1),
    ] {
        same_bodies(&scalar(source,op.clone(),"geometry"),&scalar(source,op,"brep"),count);
    }
}

#[test]
fn both_typed_diagrid_groups_keep_real_order_and_native_transform_topology() {
    for (port,typed,count,kind) in [
        ("frames","frames_brep",36,ShellKind::Outer),
        ("glass","glass_brep",14,ShellKind::Open),
    ] {
        for op in [
            n("op","transform.move",&[("offset",v(1.,2.,3.))]),
            n("op","transform.rotate_z",&[("angle_deg",f(30.))]),
            n("op","transform.rotate_axis",&[("axis",v(0.,1.,0.)),("angle_deg",f(90.))]),
        ] {
            let a=diagrid(op.clone(),port); let b=diagrid(op,typed);
            same_bodies(&a,&b,count);
            assert!(checked(&b,count).bodies.iter().all(|x|x.shells[0].kind==kind));
        }
        let copy=n("op","list.copy_to_points",&[("points",copies())]);
        same_bodies(&diagrid(copy.clone(),port),&diagrid(copy,typed),2*count);
    }
    // Actual rectangular frame solids retain the existing matched Scale,
    // Linear Array, and Offset Solid behavior; the open pane has its own
    // native geometry capability limits, not a typed-wire restriction.
    for (op,count) in [
        (n("op","transform.scale",&[("factor",v(1.25,1.25,1.25))]),36),
        (n("op","transform.linear_array",&[("count",i(2)),("step",v(4.,0.,0.))]),72),
        (n("op","solid.offset",&[("signed_distance",f(0.125))]),36),
    ] {
        same_bodies(&diagrid(op.clone(),"frames"),&diagrid(op,"frames_brep"),count);
    }
}

#[test]
fn typed_group_native_topology_and_atomic_bake_preserve_existing_member_ids() {
    let inspect=n("op","brep.deconstruct_topology",&[]);
    let a=single(&diagrid(inspect.clone(),"frames"),"edges");
    let b=single(&diagrid(inspect,"frames_brep"),"edges");
    assert!(a.diagnostics.is_empty()&&b.diagnostics.is_empty(),"{:?} {:?}",a.diagnostics,b.diagnostics);
    assert!(a.bodies.is_empty()&&b.bodies.is_empty());
    let ExactPreviewVisualValue::Topology{members: am,..}=&a.visuals[0].value else {panic!("native topology")};
    let ExactPreviewVisualValue::Topology{members: bm,..}=&b.visuals[0].value else {panic!("typed native topology")};
    assert_eq!(am.len(),36);
    assert_eq!(am.len(),bm.len());
    for (x,y) in am.iter().zip(bm) {
        assert_eq!((&x.source_node,&x.source_port,x.item,&x.topology_ids,&x.body),
                   (&y.source_node,&y.source_port,y.item,&y.topology_ids,&y.body));
    }

    let graph=diagrid(n("op","transform.move",&[("offset",v(1.,2.,3.))]),"glass_brep");
    let preview=checked(&graph,14);
    let ids=&preview.groups[0].members;
    let pins=ids.iter().enumerate().map(|(item,body)|ExactBakePin{node:"op",port:"geometry",body,item:Some(item)}).collect::<Vec<_>>();
    let baked=evaluate_exact_bake_pins(&graph,&pins).unwrap();
    assert_eq!(baked,preview.bodies);
    let mut doc=KernelSessionV2::new("typed-group").unwrap();
    doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("typed-group-cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.history_depths(),(1,0));
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    for body in baked {assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(),&body);}
}
