use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        evaluate_exact_bake_pins, evaluate_exact_node, evaluate_exact_preview_batch,
        ExactBakePin, ExactOutputPin,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2}, measure::measure,
    session::KernelSessionV2, validate::validate, BodyId, BrepBodyV2, Curve3D,
    ShellKind, Surface3D,
};

fn n(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance { id: id.into(), kind: kind.into(), position: [0.; 2],
        params: p.iter().map(|(k,v)| ((*k).into(),v.clone())).collect(), label: None }
}
fn g(nodes: Vec<NodeInstance>, links: &[(&str,&str,&str,&str)]) -> BlueprintGraph {
    BlueprintGraph { version: "1".into(), name: "native topology".into(), description: String::new(), nodes,
        wires: links.iter().map(|&(a,x,b,y)| Wire { id: format!("{a}.{x}/{b}.{y}"),
            from_node:a.into(), from_pin:x.into(), to_node:b.into(), to_pin:y.into() }).collect() }
}
fn f(x:f64)->PinValue { PinValue::Float(x) }
fn v(x:f64,y:f64,z:f64)->PinValue { PinValue::Vec3(Vec3::new(x,y,z)) }
fn stock()->NodeInstance { n("box","solid.box",&[("width",f(4.)),("depth",f(3.)),("height",f(2.)),("center",v(0.15,0.23,0.75))]) }
fn rotate()->NodeInstance { n("rot","transform.rotate_z",&[("angle_deg",f(30.))]) }
fn deconstruct()->NodeInstance { n("topology","brep.deconstruct_topology",&[]) }
fn select_edges(p:&[(&str,PinValue)])->NodeInstance { n("sel","brep.select_edges",p) }
fn select_faces(p:&[(&str,PinValue)])->NodeInstance { n("sel","brep.select_faces",p) }
fn preview(graph:&BlueprintGraph,node:&str)->Vec<BrepBodyV2> {
    let p=evaluate_exact_preview_batch(graph,&[ExactOutputPin {node:node.into(), port:"geometry".into(),body:BodyId("preview".into())}]).unwrap();
    assert!(p.diagnostics.is_empty(), "{:?}",p.diagnostics);
    assert_eq!(p.groups.len(),1);
    assert_eq!(p.bodies.len(),p.groups[0].members.len());
    for body in &p.bodies { validate(body,1e-9).unwrap(); }
    p.bodies
}
fn rotated_edge_graph(kind:&str)->BlueprintGraph {
    g(vec![stock(),rotate(),deconstruct(),select_edges(&[("direction",v(0.,0.,1.))]),
        n("edit",kind,&[("radius",f(0.2)),("distance",f(0.2))])], &[
        ("box","geometry","rot","geometry"),("rot","geometry","topology","geometry"),
        ("topology","edges","sel","edges"),("rot","geometry","edit","geometry"),("sel","edges","edit","edges")])
}
#[test]
fn four_vertical_edges_of_rotated_decimal_box_round_to_true_analytic_faces() {
    let gr=rotated_edge_graph("solid.fillet_edges_exact");
    let b=preview(&gr,"edit").remove(0);
    // The certified native multi-rail operator owns exact swept circular
    // arc profiles, rather than a sampled bevel or its single-edge Cylinder.
    assert_eq!(b.faces.iter().filter(|f|matches!(f.surface,
        Surface3D::ExtrudedSurface{profile:Curve3D::Arc{radius,..},..} if (radius-0.2).abs()<1e-9)).count(),4);
    assert_eq!(b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Arc{..})).count(),8);
    let expected=24.-(4.-std::f64::consts::PI)*0.2_f64.powi(2)*2.;
    assert!((measure(&b).unwrap().volume-expected).abs()<1e-7);
}
#[test]
fn four_vertical_edges_of_rotated_decimal_box_chamfer_closed_solid() {
    let gr=rotated_edge_graph("solid.chamfer_edges_exact");
    let b=preview(&gr,"edit").remove(0);
    assert_eq!(b.faces.len(),10);
    assert!(b.faces.iter().all(|f|matches!(f.surface,Surface3D::Plane{..})));
    assert!((measure(&b).unwrap().volume-(24.-4.*0.5*0.2_f64.powi(2)*2.)).abs()<1e-7);
}
#[test]
fn four_top_rim_edges_by_native_indices_round_on_rotated_stock() {
    let mut gr=rotated_edge_graph("solid.fillet_edges_exact");
    let stock=evaluate_exact_node(&gr,"rot",BodyId("stock".into())).unwrap();
    let max=stock.vertices.iter().map(|v|v.position.z).fold(f64::NEG_INFINITY,f64::max);
    let indices=stock.edges.iter().enumerate().filter_map(|(i,e)|match e.curve {
        Curve3D::Line{start,end} if start.z==max && end.z==max => Some(i as f64),_=>None
    }).collect::<Vec<_>>();
    assert_eq!(indices.len(),4);
    gr.nodes[3].params.insert("direction".into(),v(0.,0.,0.));
    gr.nodes[3].params.insert("indices".into(),PinValue::FloatList(indices));
    let b=preview(&gr,"edit").remove(0);
    // The native top-ring certificate uses rational degree-(2,1) NURBS
    // for exact mitred cylindrical rails, with shared rational seam edges.
    assert_eq!(b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface}
        if (surface.degree_u,surface.degree_v,surface.num_u,surface.num_v)==(2,1,3,2))).count(),4);
    assert_eq!(b.edges.iter().filter(|e|matches!(e.curve,Curve3D::NurbsCurve{..})).count(),4);
    let pi=std::f64::consts::PI;
    let radius=0.2_f64;
    let expected=24.-14.*radius.powi(2)*(1.-pi/4.)+4.*radius.powi(3)*(5./3.-pi/2.);
    assert!((measure(&b).unwrap().volume-expected).abs()<1e-8);
}
fn shell_graph()->BlueprintGraph {
    g(vec![stock(),rotate(),deconstruct(),select_faces(&[]),n("edit","solid.shell_openings_exact",&[("thickness",f(0.25))])],&[
        ("box","geometry","rot","geometry"),("rot","geometry","topology","geometry"),
        ("topology","faces","sel","faces"),("rot","geometry","edit","geometry"),("sel","faces","edit","faces")])
}
#[test]
fn selected_two_adjacent_original_faces_make_real_openings() {
    let mut gr=shell_graph();
    let stock=evaluate_exact_node(&gr,"rot",BodyId("stock".into())).unwrap();
    let selected=stock.faces.iter().enumerate().filter_map(|(i,f)|match f.surface {
        Surface3D::Plane{frame} if frame.normal.z.abs()>0.99 && frame.origin.z>0. || frame.normal.x.abs()>0.99 && frame.origin.x>0. =>Some(i as f64),
        _=>None
    }).collect::<Vec<_>>();
    assert_eq!(selected.len(),2,"actual adjacent face index oracle");
    gr.nodes[3].params.insert("indices".into(),PinValue::FloatList(selected));
    let b=preview(&gr,"edit").remove(0);
    assert!(b.shells.iter().all(|s|s.kind==ShellKind::Outer));
    assert_eq!(b.shells.len(),1);
    assert!((measure(&b).unwrap().volume-(24.-3.75*2.5*1.75)).abs()<1e-8);
}
#[test]
fn extraction_by_outward_direction_returns_open_native_sheet() {
    let mut gr=shell_graph();
    gr.nodes[3].params.insert("direction".into(),v(0.,0.,1.));
    gr.nodes[4]=n("edit","brep.extract_faces",&[]);
    gr.wires.retain(|w|!(w.to_node=="edit" && w.to_pin=="geometry"));
    let b=preview(&gr,"edit").remove(0);
    assert_eq!(b.faces.len(),1);
    assert_eq!(b.shells[0].kind,ShellKind::Open);
    assert_eq!(b.edges.len(),4);
}
#[test]
fn group_edges_preserve_order_and_one_atomic_bake_undo_redo_cold() {
    let mut gr=rotated_edge_graph("solid.chamfer_edges_exact");
    gr.nodes.push(n("group","transform.linear_array",&[("count",PinValue::Int(2)),("step",v(8.,0.,0.))]));
    for w in &mut gr.wires { if w.from_node=="rot" { w.from_node="group".into(); }}
    gr.wires.push(Wire{id:"array".into(),from_node:"rot".into(),from_pin:"geometry".into(),to_node:"group".into(),to_pin:"geometry".into()});
    let bs=preview(&gr,"edit");
    assert_eq!(bs.len(),2);
    assert!((measure(&bs[1]).unwrap().centroid-measure(&bs[0]).unwrap().centroid-Vec3::new(8.,0.,0.)).length()<1e-9);
    let ids=[BodyId("member0".into()),BodyId("member1".into())];
    let pins:Vec<_>=ids.iter().enumerate().map(|(i,b)|ExactBakePin{node:"edit",port:"geometry",body:b,item:Some(i)}).collect();
    let baked=evaluate_exact_bake_pins(&gr,&pins).unwrap();
    for (p,b) in bs.iter().zip(&baked) { let mut p=p.clone(); p.id=b.id.clone();assert_eq!(p,*b); }
    let mut doc=KernelSessionV2::new("feature program").unwrap();
    doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
    let mut doc=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    for b in &baked { assert_eq!(doc.body(&EntityIdV2::from(&b.id)).unwrap(),b); }
    doc.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(doc.entities().count(),0);
    doc.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(doc.entities().count(),2);
}
#[test]
fn foreign_body_refs_do_not_guess_equal_local_edge_ids() {
    let mut gr=rotated_edge_graph("solid.chamfer_edges_exact");
    gr.wires.iter_mut().find(|w|w.to_node=="edit" && w.to_pin=="geometry").unwrap().from_node="box".into();
    let pin=ExactOutputPin{node:"edit".into(),port:"geometry".into(),body:BodyId("output".into())};
    let p=evaluate_exact_preview_batch(&gr,&[pin]).unwrap();
    assert!(p.bodies.is_empty());
    assert!(p.diagnostics[0].message.contains("source"),"{:?}",p.diagnostics);
}
#[test]
fn deconstruct_returns_real_owned_references_and_selection_after_graph_round_trip() {
    use tomo_blueprint::evaluator::brep_v2_bridge::evaluate_exact_topology_refs;
    let gr=rotated_edge_graph("solid.fillet_edges_exact");
    let stock=evaluate_exact_node(&gr,"rot",BodyId("stock".into())).unwrap();
    for (port,ids) in [
        ("edges",stock.edges.iter().map(|r|r.id.0.clone()).collect::<Vec<_>>()),
        ("faces",stock.faces.iter().map(|r|r.id.0.clone()).collect()),
        ("vertices",stock.vertices.iter().map(|r|r.id.0.clone()).collect()),
    ] {
        let refs=evaluate_exact_topology_refs(&gr,"topology",port).unwrap();
        assert_eq!(refs.len(),ids.len());
        assert!(refs.iter().all(|r|r.source_node=="rot"&&r.source_port=="geometry"&&r.item==0));
        assert_eq!(refs.iter().map(|r|r.topology_id.clone()).collect::<Vec<_>>(),ids);
    }
    let refs=evaluate_exact_topology_refs(&gr,"sel","edges").unwrap();
    assert_eq!(refs.len(),4);
    assert!(refs.iter().all(|r|stock.edges.iter().any(|e|e.id.0==r.topology_id&&
        matches!(e.curve,Curve3D::Line{start,end} if (end-start).normalize().cross(Vec3::unit_z()).length()<1e-9))));
    let cold:BlueprintGraph=serde_json::from_str(&serde_json::to_string(&gr).unwrap()).unwrap();
    assert_eq!(evaluate_exact_topology_refs(&cold,"sel","edges").unwrap(),refs);
}
#[test]
fn a_circular_native_edge_selected_by_index_creates_real_torus() {
    let mut gr=rotated_edge_graph("solid.fillet_edges_exact");
    gr.nodes[0]=n("box","solid.cylinder",&[("radius",f(4.)),("height",f(6.)),("base",v(0.15,0.23,0.))]);
    let original=evaluate_exact_node(&gr,"rot",BodyId("column".into())).unwrap();
    let index=original.edges.iter().position(|e|matches!(e.curve,Curve3D::Circle{..})).unwrap();
    gr.nodes[3].params=std::collections::HashMap::from([("indices".into(),PinValue::FloatList(vec![index as f64]))]);
    gr.nodes[4].params.insert("radius".into(),f(1.));
    let b=preview(&gr,"edit").remove(0);
    assert!(b.faces.iter().any(|f|matches!(f.surface,Surface3D::Torus{major_radius:3.,minor_radius:1.,..})));
    assert!((measure(&b).unwrap().volume-std::f64::consts::PI*(80.+9.+1.5*std::f64::consts::PI+2./3.)).abs()<1e-8);
}
#[test]
fn unselected_opening_set_keeps_the_explicit_sealed_shell_mode() {
    let mut gr=shell_graph();
    gr.wires.retain(|w|!(w.to_node=="edit"&&w.to_pin=="faces"));
    let b=preview(&gr,"edit").remove(0);
    assert_eq!(b.shells.len(),2);
    assert!(b.shells.iter().any(|s|s.kind==ShellKind::Void));
    assert!((measure(&b).unwrap().volume-(24.-3.5*2.5*1.5)).abs()<1e-8);
}
#[test]
fn topology_composes_with_actual_typed_brep_output_and_exact_downstream_transform() {
    let mut gr=rotated_edge_graph("solid.fillet_edges_exact");
    gr.nodes[0]=n("box","nurbs.cylinder",&[("radius",f(4.)),("height",f(6.))]);
    gr.nodes.remove(1); // The typed B-Rep pin can enter topology directly.
    gr.wires.retain(|w|w.to_node!="rot");
    for w in &mut gr.wires {if w.from_node=="rot" {w.from_node="box".into();w.from_pin="brep".into();}}
    let source=tomo_blueprint::evaluator::brep_v2_bridge::evaluate_exact_port(
        &gr,"box","brep",BodyId("stock".into())).unwrap();
    let rim=source.edges.iter().position(|e|matches!(e.curve,Curve3D::Circle{..})).unwrap();
    gr.nodes.iter_mut().find(|n|n.id=="sel").unwrap().params=
        std::collections::HashMap::from([("indices".into(),PinValue::FloatList(vec![rim as f64]))]);
    let refs=tomo_blueprint::evaluator::brep_v2_bridge::evaluate_exact_topology_refs(&gr,"topology","edges").unwrap();
    assert!(refs.iter().all(|r|r.source_node=="box"&&r.source_port=="brep"));
    let result=preview(&gr,"edit").remove(0);
    let mut direct=evaluate_exact_node(&gr,"edit",BodyId("single".into())).unwrap();
    direct.id=result.id.clone();assert_eq!(direct,result);
    gr.nodes.push(n("moved","transform.move",&[("offset",v(0.15,0.23,5.))]));
    gr.wires.push(Wire{id:"edited-to-move".into(),from_node:"edit".into(),from_pin:"geometry".into(),to_node:"moved".into(),to_pin:"geometry".into()});
    let moved=preview(&gr,"moved").remove(0);
    let mut expected=result.moved_in_world(Vec3::new(0.15,0.23,5.)).unwrap();
    expected.id=moved.id.clone();assert_eq!(expected,moved);
}
