use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,TreeBranch,Wire,evaluator::brep_v2_bridge::{evaluate_exact_preview_batch,evaluate_exact_bake_pins,ExactBakePin,ExactOutputPin,ExactPreviewVisualValue}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::BodyId;
fn node(id:&str,kind:&str,params:&[(&str,PinValue)])->NodeInstance{
 NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],label:None,params:params.iter().map(|(k,v)|((*k).into(),v.clone())).collect()}
}
fn roof()->BlueprintGraph{
 let mut points=(0..3).flat_map(|j|(0..3).map(move |i|Vec3::new(i as f64*2.,j as f64*2.,4.))).collect::<Vec<_>>();
 points.push(Vec3::new(2.+1e-8,2.,4.));
 let faces=vec![vec![0.,1.,4.,3.],vec![1.,2.,5.,9.],vec![3.,4.,7.,6.],vec![4.,5.,8.,7.]].into_iter().enumerate().map(|(i,items)|TreeBranch{path:vec![3,i as i32],items}).collect();
 let nodes=vec![
  node("mesh","physics.mesh_topology",&[("points",PinValue::Vec3List(points)),("faces",PinValue::FloatTree(faces)),("weld_tolerance",PinValue::Float(1e-6))]),
  node("anchor","physics.anchor",&[]),
  node("springs","physics.spring",&[("rest_lengths",PinValue::FloatList(vec![1.8])),("stiffness",PinValue::Float(8.))]),
  node("load","physics.load",&[("indices",PinValue::FloatList(vec![4.])),("force",PinValue::Vec3(Vec3::new(0.,0.,-1.)))]),
  node("merge","physics.merge_goals",&[]),node("solve","physics.solve",&[]),node("mesh-view","physics.mesh_display",&[]),
 ];
 let wires=[("mesh","boundary_indices","anchor","indices"),("mesh","edges_a","springs","a"),("mesh","edges_b","springs","b"),("anchor","goals","merge","a"),("springs","goals","merge","b"),("load","goals","merge","c"),("merge","goals","solve","goals"),("mesh","points","solve","points"),("solve","points","mesh-view","points"),("mesh","faces","mesh-view","faces")].into_iter().map(|(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect();
 BlueprintGraph{version:"1".into(),name:"Welded roof lattice".into(),description:String::new(),nodes,wires}
}
fn preview(g:&BlueprintGraph)->tomo_blueprint::evaluator::brep_v2_bridge::ExactPreviewBatch{
 evaluate_exact_preview_batch(g,&[ExactOutputPin{node:"mesh-view".into(),port:"display".into(),body:BodyId("mesh-visual".into())}]).unwrap()
}
#[test]
fn welded_mesh_routes_boundary_and_edges_into_actual_solver_and_only_visualizes_faces(){
 let g=roof();let batch=preview(&g);
 assert!(batch.diagnostics.is_empty(),"{:?}",batch.diagnostics);assert!(batch.bodies.is_empty());assert_eq!(batch.visuals.len(),1);
 let ExactPreviewVisualValue::Mesh{points,triangles,edges}=&batch.visuals[0].value else{panic!("expected mesh display receipt")};
 assert_eq!(points.len(),9);assert_eq!(triangles.len(),8);assert_eq!(edges.len(),12);
 assert_eq!(triangles[2],[1,2,5]);assert_eq!(triangles[3],[1,5,4]);
 for (i,p) in points.iter().enumerate(){if i!=4{assert_eq!(p.z,4.);}}
 assert!(points[4].z<4.&&points[4].z>3.);assert!((points[4].x-2.).abs()<1e-8);assert!((points[4].y-2.).abs()<1e-8);
 let id=BodyId("not-bake".into());assert!(evaluate_exact_bake_pins(&g,&[ExactBakePin{node:"mesh-view",port:"display",body:&id,item:None}]).is_err());
}
#[test]
fn invalid_weld_collapse_has_no_mesh_receipt(){
 let mut g=roof();g.nodes[0].params.insert("weld_tolerance".into(),PinValue::Float(3.));
 let batch=preview(&g);assert!(batch.bodies.is_empty()&&batch.visuals.is_empty());assert!(!batch.diagnostics.is_empty());assert!(batch.diagnostics[0].message.contains("collapses")||batch.diagnostics[0].message.contains("repeats"));
}

fn wire(a: &str, x: &str, b: &str, y: &str) -> Wire {
    Wire { id: format!("{a}.{x}/{b}.{y}"), from_node: a.into(), from_pin: x.into(), to_node: b.into(), to_pin: y.into() }
}

#[test]
fn welded_quad_membrane_area_goal_and_display_share_particle_indices() {
    let mut g = roof();
    let base = preview(&g);
    let ExactPreviewVisualValue::Mesh { points: base_points, .. } = &base.visuals[0].value else { panic!("mesh") };
    g.nodes.push(node("area", "physics.area_tension", &[("tension", PinValue::Float(3.))]));
    g.wires.extend([wire("mesh","faces","area","faces"), wire("area","goals","merge","d")]);
    let batch = preview(&g);
    assert!(batch.diagnostics.is_empty(), "{:?}", batch.diagnostics);
    assert!(batch.bodies.is_empty());
    let ExactPreviewVisualValue::Mesh { points, triangles, edges } = &batch.visuals[0].value else { panic!("mesh") };
    assert_eq!((points.len(), triangles.len(), edges.len()), (9, 8, 12));
    assert!(points[4].z > base_points[4].z && points[4].z < 4.);
    for i in 0..9 { if i != 4 { assert_eq!(points[i], base_points[i]); } }
}

#[test]
fn closed_shell_pressure_expands_and_contracts_through_mesh_topology_and_visual() {
    let points = vec![Vec3::new(0.,0.,0.),Vec3::new(1.,0.,0.),Vec3::new(0.,1.,0.),Vec3::new(0.,0.,1.)];
    let faces = [[0.,2.,1.],[0.,1.,3.],[0.,3.,2.],[1.,2.,3.]].into_iter().enumerate().map(|(i,f)| TreeBranch { path:vec![9,i as i32], items:f.to_vec() }).collect();
    let mut g=BlueprintGraph { version:"1".into(),name:"Pressure shell".into(),description:String::new(),
        nodes:vec![node("mesh","physics.mesh_topology",&[("points",PinValue::Vec3List(points.clone())),("faces",PinValue::FloatTree(faces))]),
        node("anchor","physics.anchor",&[("indices",PinValue::FloatList(vec![0.,1.,2.]))]),
        node("springs","physics.spring",&[("stiffness",PinValue::Float(30.))]),
        node("pressure","physics.pressure",&[("pressure",PinValue::Float(1.))]),
        node("merge","physics.merge_goals",&[]),node("solve","physics.solve",&[]),node("mesh-view","physics.mesh_display",&[])],
        wires:vec![wire("mesh","edges_a","springs","a"),wire("mesh","edges_b","springs","b"),wire("mesh","faces","pressure","faces"),
        wire("anchor","goals","merge","a"),wire("springs","goals","merge","b"),wire("pressure","goals","merge","c"),wire("merge","goals","solve","goals"),
        wire("mesh","points","solve","points"),wire("solve","points","mesh-view","points"),wire("mesh","faces","mesh-view","faces")] };
    for pressure in [1.,-1.] {
        g.nodes[3].params.insert("pressure".into(),PinValue::Float(pressure));
        let batch=preview(&g);
        assert!(batch.diagnostics.is_empty(), "{:?}", batch.diagnostics);
        assert!(batch.bodies.is_empty());
        let ExactPreviewVisualValue::Mesh { points: solved, triangles, edges } = &batch.visuals[0].value else { panic!("mesh") };
        assert_eq!(triangles.len(),4);
        assert_eq!(edges.len(),6);
        assert_eq!(&solved[..3],&points[..3]);
        assert!((solved[3].z-1.)*pressure>0.);
    }
}

#[test]
fn matched_native_curves_and_particle_mesh_coexist_in_one_read_only_batch() {
    let mut graph = roof();
    graph.nodes.push(node("curve", "curve.line", &[("start", PinValue::Vec3(Vec3::new(0., 0., 0.))), ("end", PinValue::Vec3(Vec3::new(1., 0., 0.)))]));
    graph.nodes.push(node("moved", "transform.move", &[("offset", PinValue::Vec3List(vec![Vec3::new(0., 2., 0.), Vec3::new(0., 3., 0.)]))]));
    graph.wires.push(wire("curve", "curve", "moved", "geometry"));
    let batch = evaluate_exact_preview_batch(&graph, &[
        ExactOutputPin { node:"mesh-view".into(), port:"display".into(), body:BodyId("mesh".into()) },
        ExactOutputPin { node:"moved".into(), port:"geometry".into(), body:BodyId("curve-list".into()) },
    ]).unwrap();
    assert!(batch.diagnostics.is_empty(), "{:?}", batch.diagnostics);
    assert!(batch.bodies.is_empty());
    assert_eq!(batch.visuals.len(),2);
    assert!(batch.visuals.iter().any(|v| matches!(&v.value,ExactPreviewVisualValue::Mesh{points,triangles,..} if points.len()==9 && triangles.len()==8)));
    assert!(batch.visuals.iter().any(|v| matches!(&v.value,ExactPreviewVisualValue::Curves(curves) if curves.len()==2)));
}

#[test]
fn same_mesh_and_particle_preview_pins_report_one_actual_solver_at_each_budget() {
    use tomo_blueprint::evaluator::physics_report::PhysicsSolverReportStatus as Status;
    let mut g = roof();
    let pins = [
        ExactOutputPin { node: "mesh-view".into(), port: "display".into(), body: BodyId("mesh".into()) },
        ExactOutputPin { node: "solve".into(), port: "points".into(), body: BodyId("particles".into()) },
    ];
    for n in [0, 1, 1200] {
        g.nodes.iter_mut().find(|n| n.id == "solve").unwrap().params.insert("max_iterations".into(), PinValue::Int(n));
        let batch = evaluate_exact_preview_batch(&g, &pins).unwrap();
        assert!(batch.diagnostics.is_empty(), "{:?}", batch.diagnostics);
        assert!(batch.bodies.is_empty());
        let ExactPreviewVisualValue::Mesh { points, .. } = &batch.visuals[0].value else { panic!("mesh") };
        let ExactPreviewVisualValue::Points(sol) = &batch.visuals[1].value else { panic!("particles") };
        assert_eq!(points, sol);
        assert_eq!(points.len(), 9);
        assert_eq!(batch.physics_reports.len(), 1);
        let report = &batch.physics_reports[0];
        let metrics = report.metrics.as_ref().unwrap();
        assert_eq!(report.node, "solve");
        assert_eq!(metrics.particle_count, points.len());
        if n < 2 {
            assert_eq!(report.status, Status::IterationLimit);
            assert_eq!(metrics.iterations, n as u64);
            assert!(metrics.max_free_force > 1e-6);
        } else {
            assert_eq!(report.status, Status::Equilibrium);
            assert!(metrics.iterations > 1 && metrics.iterations <= n as u64);
            assert!(metrics.max_free_force <= 1e-6);
            assert!(points[4].z < 4. && metrics.max_distance_error > 0.);
        }
        let mesh_only = evaluate_exact_preview_batch(&g, &pins[..1]).unwrap();
        assert_eq!(batch.physics_reports, mesh_only.physics_reports);
        println!("roof preview budget={n}: {:?}", report);
    }
    g.nodes.iter_mut().find(|n| n.id == "solve").unwrap().params.insert("force_tolerance".into(), PinValue::Float(0.));
    let batch = evaluate_exact_preview_batch(&g, &pins).unwrap();
    assert!(batch.visuals.is_empty() && batch.bodies.is_empty());
    assert_eq!(batch.diagnostics.len(), 2);
    assert_eq!(batch.physics_reports.len(), 1);
    assert_eq!(batch.physics_reports[0].node, "solve");
    assert_eq!(batch.physics_reports[0].status, Status::Invalid);
    assert!(batch.physics_reports[0].metrics.is_none());
    // Reach only the independent native curve, not the now-invalid solver.
    g.nodes.push(node("line", "curve.line", &[
        ("start", PinValue::Vec3(Vec3::zero())), ("end", PinValue::Vec3(Vec3::unit_x()))
    ]));
    let unrelated = evaluate_exact_preview_batch(&g, &[
        ExactOutputPin { node: "line".into(), port: "curve".into(), body: BodyId("line-preview".into()) }
    ]).unwrap();
    assert!(unrelated.diagnostics.is_empty());
    assert_eq!(unrelated.visuals.len(), 1);
    assert!(unrelated.physics_reports.is_empty());
}
