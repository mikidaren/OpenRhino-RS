use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,evaluator::brep_v2_bridge::{evaluate_exact_port,evaluate_exact_preview_batch,evaluate_exact_bake_pins,bake_exact_ports,evaluate_exact_document_output,ExactDocumentEvaluator,ExactBakePin,ExactOutputPin}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,ShellKind,session::KernelSessionV2,command::KernelCommandV2};
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance{NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}}
fn g(nodes:Vec<NodeInstance>,edges:&[(&str,&str,&str,&str)])->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"Native output ownership".into(),description:String::new(),nodes,wires:edges.iter().map(|&(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect()}}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn line(id:&str,start:PinValue,end:PinValue)->NodeInstance{n(id,"curve.line",&[("start",start),("end",end)])}
fn circles_and_surfaces()->BlueprintGraph{
 g(vec![n("cylinder","nurbs.cylinder",&[]),n("sphere","nurbs.sphere",&[]),n("torus","nurbs.torus",&[]),line("meridian",v(2.,0.,0.),v(2.,0.,3.)),n("revolve","nurbs.revolve",&[("angle_deg",PinValue::Float(90.))]),
 line("rail_a",v(0.,0.,0.),v(0.,3.,0.)),line("rail_b",v(4.,0.,0.),v(4.,3.,0.)),line("section",v(0.,0.,0.),v(4.,0.,0.)),n("sweep1","nurbs.sweep1",&[]),n("sweep2","nurbs.sweep2",&[]),n("profiles","list.collect_curves",&[]),n("sections","list.collect_curves",&[]),n("loft","nurbs.loft",&[]),n("circle","curve.circle",&[]),n("extrude","nurbs.extrude",&[]),n("planar","nurbs.planar_trimmed",&[])],&[("meridian","curve","revolve","curve"),("rail_a","curve","sweep1","rail"),("section","curve","sweep1","profile"),("rail_a","curve","sweep2","rail1"),("rail_b","curve","sweep2","rail2"),("section","curve","profiles","c0"),("profiles","curves","sweep2","profiles"),("rail_a","curve","sections","c0"),("rail_b","curve","sections","c1"),("sections","curves","loft","curves"),("circle","curve","extrude","curve"),("circle","curve","planar","outer_curve")])
}
#[test]
fn all_certified_brep_geometry_aliases_have_exact_same_native_body_and_no_duplicate_bake(){
 let gr=circles_and_surfaces();let id=BodyId("same".into());let second=BodyId("second".into());
 for node in ["cylinder","sphere","torus","revolve","sweep1","sweep2","loft","extrude","planar"]{
  let a=evaluate_exact_port(&gr,node,"geometry",id.clone()).unwrap();let b=evaluate_exact_port(&gr,node,"brep",id.clone()).unwrap();assert_eq!(a,b,"{node}");
  let mut doc=KernelSessionV2::new("alias").unwrap();
  // Raw ports do not carry separate authored material sinks. Distinct names
  // for the same body may not independently mint a second output.
  assert!(bake_exact_ports(&gr,[(node,"geometry",&id),(node,"brep",&second)],&mut doc,0).is_err(),"duplicate {node}");
  assert_eq!(doc.entities().count(),0);assert_eq!(doc.revision(),0);
  assert!(evaluate_exact_bake_pins(&gr,&[ExactBakePin{node,port:"geometry",body:&id,item:None},ExactBakePin{node,port:"brep",body:&second,item:None}]).is_err(),"duplicate {node}");
  // Repeating exactly the same port with distinct explicit document IDs is a
  // deliberate copy, not a pair of alternate names for one output.
  bake_exact_ports(&gr,[(node,"brep",&id),(node,"brep",&second)],&mut doc,0).unwrap();assert_eq!(doc.entities().count(),2);doc.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(doc.entities().count(),0);
 }
}
fn diagrid()->BlueprintGraph{
 g(vec![n("profile","curve.polyline",&[("points_json",PinValue::String("[[4,0,0],[3.8,0,2],[3,0,4]]".into())),("closed",PinValue::Bool(false))]),n("revolve","nurbs.revolve",&[]),n("panel","panel.diagrid_brep",&[("u_divs",PinValue::Int(2)),("v_divs",PinValue::Int(8))]),n("frames","output.nurbs_brep",&[("layer",PinValue::String("Frame".into()))]),n("glass","output.nurbs_brep",&[("layer",PinValue::String("Glazing".into())),("opacity",PinValue::Float(0.4))])],&[("profile","curve","revolve","curve"),("revolve","brep","panel","brep"),("panel","frames_brep","frames","brep"),("panel","glass_brep","glass","brep")])
}
#[test]
fn diagrid_aliases_do_not_duplicate_members_or_merge_distinct_physical_groups(){
 let gr=diagrid();let mut counts=vec![];
 for (a,b) in [("frames","frames_brep"),("glass","glass_brep")] {
  let batch=|port|evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"panel".into(),port:String::from(port),body:BodyId("native".into())}]).unwrap();
  let x=batch(a);let y=batch(b);assert!(x.diagnostics.is_empty()&&y.diagnostics.is_empty());assert_eq!(x.bodies,y.bodies);assert!(!x.bodies.is_empty());
  let count=x.bodies.len();counts.push(count);
  let ids=(0..2*count).map(|i|BodyId(format!("member:{i}"))).collect::<Vec<_>>();
  let pins=ids.iter().enumerate().map(|(i,body)|ExactBakePin{node:"panel",port:if i<count{a}else{b},body,item:Some(i%count)}).collect::<Vec<_>>();
  assert!(evaluate_exact_bake_pins(&gr,&pins).is_err(),"same physical Diagrid group duplicated via {a}/{b}");
 }
 let ids=(0..counts.iter().sum::<usize>()).map(|i|BodyId(format!("distinct:{i}"))).collect::<Vec<_>>();
 let pins=ids.iter().enumerate().map(|(i,body)|ExactBakePin{node:"panel",port:if i<counts[0]{"frames_brep"}else{"glass"},body,item:Some(if i<counts[0]{i}else{i-counts[0]})}).collect::<Vec<_>>();
 let bodies=evaluate_exact_bake_pins(&gr,&pins).unwrap();assert_eq!(bodies.len(),ids.len());
 assert!(bodies[..counts[0]].iter().all(|b|b.shells[0].kind==ShellKind::Outer));assert!(bodies[counts[0]..].iter().all(|b|b.shells[0].kind==ShellKind::Open));
 // The selected output-node API still publishes independent authored
 // materials, and retains the source port rather than rewriting the user's graph.
 let frames=evaluate_exact_document_output(&gr,"frames","frame").unwrap();let glass=evaluate_exact_document_output(&gr,"glass","glazing").unwrap();
 assert_eq!(frames.source_port,"frames_brep");assert_eq!(glass.source_port,"glass_brep");assert_eq!(frames.layer,"Frame");assert_eq!(glass.layer,"Glazing");assert_eq!(glass.opacity,0.4);
}

fn diagrid_pin(port: &str, body: &str) -> ExactOutputPin {
    ExactOutputPin { node: "panel".into(), port: port.into(), body: BodyId(body.into()) }
}

#[test]
fn raw_diagrid_four_sockets_preview_two_physical_owners_in_request_order() {
    let gr = diagrid();
    // Both spelling orders and opposite physical-group order must work.
    for ports in [
        ["frames", "glass", "frames_brep", "glass_brep"],
        ["glass_brep", "frames_brep", "glass", "frames"],
        ["frames_brep", "glass", "frames", "glass_brep"],
        ["glass", "frames", "glass_brep", "frames_brep"],
    ] {
        let pins = ports.iter().enumerate().map(|(i, port)|
            diagrid_pin(port, &format!("preview:{i}"))).collect::<Vec<_>>();
        let batch = evaluate_exact_preview_batch(&gr, &pins).unwrap();
        assert!(batch.diagnostics.is_empty() && batch.visuals.is_empty(), "{:?}", batch.diagnostics);
        assert_eq!(batch.bodies.len(), 50, "four aliases must not evaluate 100 bodies");
        assert_eq!(batch.groups.len(), 4, "account for all request IDs");
        let mut expected = Vec::new();
        for (i, (pin, group)) in pins.iter().zip(&batch.groups).enumerate() {
            let frames = pin.port.starts_with("frames");
            let pair = if frames { ["frames", "frames_brep"] } else { ["glass", "glass_brep"] };
            let count = if frames { 36 } else { 14 };
            assert_eq!(group.body, pin.body);
            assert!(group.branches.is_none(), "Diagrid is an ordered flat list");
            let owner = pins.iter().position(|p| pair.contains(&p.port.as_str())).unwrap();
            if i == owner {
                assert!(group.alias_of.is_none());
                assert_eq!(group.aliases.len(), 2);
                assert!(pair.iter().all(|a| group.aliases.iter().any(|b| b == a)));
                assert_eq!(group.members, (0..count).map(|index| BodyId(format!("{}:item:{index}", pin.body.0))).collect::<Vec<_>>());
                // This owner must be byte-for-byte the same editable native
                // geometry as requesting either spelling on its own.
                let single = evaluate_exact_preview_batch(&gr, &[pin.clone()]).unwrap();
                assert!(single.diagnostics.is_empty());
                assert_eq!(single.bodies.len(), count);
                assert!(single.bodies.iter().all(|body|
                    body.shells[0].kind == if frames { ShellKind::Outer } else { ShellKind::Open }));
                expected.extend(single.bodies);
            } else {
                assert_eq!(group.alias_of.as_ref(), Some(&pins[owner].body));
                assert!(group.members.is_empty() && group.aliases.is_empty());
            }
        }
        assert_eq!(batch.bodies, expected, "triangles and labels do not decide geometry ownership");
    }
}

#[test]
fn diagrid_bake_from_two_alias_owners_retains_geometry_and_atomic_history() {
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    let gr = diagrid();
    let preview = evaluate_exact_preview_batch(&gr, &[
        diagrid_pin("glass_brep", "panes"), diagrid_pin("frames", "steel"),
        diagrid_pin("glass", "panes-alias"), diagrid_pin("frames_brep", "steel-alias"),
    ]).unwrap();
    assert!(preview.diagnostics.is_empty());
    let ids = (0..64).map(|i| BodyId(format!("document:{i}"))).collect::<Vec<_>>();
    // Alternate spellings are legal for the two complete physical groups.
    // A repeated whole glass group under a different spelling is not a copy.
    let mut pins = ids[..50].iter().enumerate().map(|(i, body)| ExactBakePin {
        node: "panel", port: if i < 14 { "glass" } else { "frames_brep" },
        body, item: Some(if i < 14 { i } else { i - 14 }),
    }).collect::<Vec<_>>();
    let mut doc = KernelSessionV2::new("diagrid-alias-atomic").unwrap();
    let empty = doc.export_checkpoint_json().unwrap();
    pins.extend(ids[50..].iter().enumerate().map(|(i, body)| ExactBakePin {
        node: "panel", port: "glass_brep", body, item: Some(i),
    }));
    // Same evaluate-then-import boundary used by exact Bake: the error never
    // sends a partial set to KernelSessionV2.
    let rejected = evaluate_exact_bake_pins(&gr, &pins);
    assert!(rejected.is_err(), "duplicate group must be rejected");
    assert_eq!(doc.export_checkpoint_json().unwrap(), empty);
    assert_eq!(doc.revision(), 0);
    pins.truncate(50);
    let bodies = evaluate_exact_bake_pins(&gr, &pins).unwrap();
    assert_eq!(bodies.len(), 50);
    // Use the exact same identities only for read-only geometry comparisons.
    // Publishing uses the independent document IDs above, never preview IDs.
    let receipt_pins = preview.bodies.iter().enumerate().map(|(i, body)| ExactBakePin {
        node: "panel", port: if i < 14 { "glass" } else { "frames_brep" },
        body: &body.id, item: Some(if i < 14 { i } else { i - 14 }),
    }).collect::<Vec<_>>();
    assert_eq!(evaluate_exact_bake_pins(&gr, &receipt_pins).unwrap(), preview.bodies);
    let canonical = pins.iter().map(|pin| ExactBakePin {
        node: pin.node, port: if pin.port == "glass" { "glass_brep" } else { "frames" },
        body: pin.body, item: pin.item,
    }).collect::<Vec<_>>();
    assert_eq!(evaluate_exact_bake_pins(&gr, &canonical).unwrap(), bodies);
    doc.import_bodies_atomic_at(0, bodies.clone()).unwrap();
    assert_eq!(doc.revision(), 1);
    assert_eq!(doc.entities().count(), 50);
    let mut cold = KernelSessionV2::import_checkpoint_json("diagrid-cold", &doc.export_checkpoint_json().unwrap()).unwrap();
    for body in &bodies {
        assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 50);
    for body in &bodies {
        assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
    }
    // Independent output-node metadata must still be authored by its sink.
    let steel = evaluate_exact_document_output(&gr, "frames", "steel-output").unwrap();
    let panes = evaluate_exact_document_output(&gr, "glass", "glass-output").unwrap();
    assert_eq!((steel.layer.as_str(), steel.source_port.as_str(), steel.bodies.len()), ("Frame", "frames_brep", 36));
    assert_eq!((panes.layer.as_str(), panes.source_port.as_str(), panes.bodies.len()), ("Glazing", "glass_brep", 14));
    assert_eq!(panes.opacity, 0.4);
}

#[test]
fn stock_move_keeps_a_certified_brep_exact_through_both_authored_sinks_and_bake() {
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    use tomo_nurbs::brep::v2::session_document::{DocumentIdV2, DocumentLayerV2};

    let shift = Vec3::new(0.6, -2.0, 3.0);
    let graph = g(
        vec![
            n("source", "nurbs.cylinder", &[]),
            n("move", "transform.move", &[("offset", PinValue::Vec3(shift))]),
            n("viewport", "output.viewport", &[]),
            n("typed", "output.nurbs_brep", &[
                ("name", PinValue::String("Moved column".into())),
                ("layer", PinValue::String("Structure".into())),
            ]),
            n("sibling", "output.nurbs_brep", &[]),
        ],
        &[
            ("source", "brep", "move", "geometry"),
            ("move", "geometry", "viewport", "geometry"),
            ("move", "geometry", "typed", "brep"),
            ("source", "geometry", "sibling", "brep"),
        ],
    );
    let body_id = BodyId("published:0".into());
    let source = evaluate_exact_port(&graph, "source", "brep", body_id.clone()).unwrap();
    let expected = source.moved_in_world(shift).unwrap();
    assert_ne!(source.placement, expected.placement);
    assert_eq!(source.shells[0].kind, ShellKind::Outer);

    let viewport = evaluate_exact_document_output(&graph, "viewport", "published").unwrap();
    let typed = evaluate_exact_document_output(&graph, "typed", "published").unwrap();
    let sibling = evaluate_exact_document_output(&graph, "sibling", "published").unwrap();
    assert_eq!((&*typed.source_node, &*typed.source_port), ("move", "geometry"));
    assert_eq!((&*typed.name, &*typed.layer), ("Moved column", "Structure"));
    assert_eq!(typed.bodies, vec![expected.clone()]);
    assert_eq!(viewport.bodies, typed.bodies);
    assert_eq!(sibling.bodies, vec![source]);

    let preview = evaluate_exact_preview_batch(&graph, &[ExactOutputPin {
        node: "move".into(), port: "geometry".into(), body: body_id.clone(),
    }]).unwrap();
    assert!(preview.diagnostics.is_empty());
    assert_eq!(preview.bodies, vec![expected.clone()]);
    let baked = evaluate_exact_bake_pins(&graph, &[ExactBakePin {
        node: "move", port: "geometry", body: &body_id, item: None,
    }]).unwrap();
    assert_eq!(baked, preview.bodies);

    let mut doc = KernelSessionV2::new("stock-move-brep").unwrap();
    let layer_id = DocumentIdV2("00000000-0000-4000-8000-000000000001".into());
    let object_id = DocumentIdV2("00000000-0000-4000-8000-000000000002".into());
    let entity_id = EntityIdV2(body_id.0);
    doc.import_bodies_on_new_layer_at(0, DocumentLayerV2 {
        id: layer_id.clone(), name: typed.layer, parent: None, material: None,
        color: [52, 65, 79, 0], plot_color: [52, 65, 79, 0], plot_weight_mm: 0.25,
        visible: true, locked: false, expanded: true,
    }, vec![(object_id.clone(), baked.into_iter().next().unwrap())]).unwrap();
    assert_eq!(doc.history_depths(), (1, 0));
    let check = |doc: &KernelSessionV2| {
        assert_eq!(doc.entities().count(), 1);
        assert_eq!(doc.body(&entity_id).unwrap(), &expected);
        let owned = doc.document_graph().unwrap();
        assert_eq!(owned.layers[0].name, "Structure");
        assert_eq!(owned.objects[0].id, object_id);
        assert_eq!(owned.objects[0].layer, layer_id);
    };
    check(&doc);
    let archive = doc.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-stock-move-brep", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    check(&cold);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    assert!(cold.document_graph().is_none());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    check(&cold);
}

#[test]
fn a_stock_move_of_a_curve_cannot_publish_a_brep_sink_or_bake_a_body() {
    let graph = g(
        vec![
            line("source", v(0., 0., 0.), v(1., 0., 0.)),
            n("move", "transform.move", &[("offset", v(1., 2., 3.))]),
            n("sink", "output.nurbs_brep", &[]),
        ],
        &[("source", "curve", "move", "geometry"), ("move", "geometry", "sink", "brep")],
    );
    let id = BodyId("not-a-body".into());
    let preview = evaluate_exact_preview_batch(&graph, &[ExactOutputPin {
        node: "move".into(), port: "geometry".into(), body: id.clone(),
    }]).unwrap();
    assert!(preview.diagnostics.is_empty());
    assert_eq!(preview.visuals.len(), 1);
    assert!(preview.bodies.is_empty());
    assert!(evaluate_exact_document_output(&graph, "sink", "invalid").is_err());
    assert!(evaluate_exact_bake_pins(&graph, &[ExactBakePin {
        node: "move", port: "geometry", body: &id, item: None,
    }]).is_err());
}

#[test]
fn prepared_document_outputs_keep_source_order_ids_metadata_and_failure_isolation() {
    let mut graph = diagrid();
    graph.nodes.push(n("broken", "output.viewport", &[]));
    let prepared = ExactDocumentEvaluator::new(&graph).unwrap();
    let expected_error = evaluate_exact_document_output(&graph, "broken", "bad").err().unwrap().to_string();

    for (node, prefix) in [("glass", "panes"), ("broken", "bad"), ("frames", "steel"), ("glass", "second-panes")] {
        if node == "broken" {
            assert_eq!(prepared.evaluate(node, prefix).err().unwrap().to_string(), expected_error);
            continue;
        }
        let exact = prepared.evaluate(node, prefix).unwrap();
        let reference = evaluate_exact_document_output(&graph, node, prefix).unwrap();
        assert_eq!(exact.node, reference.node);
        assert_eq!(exact.source_node, reference.source_node);
        assert_eq!(exact.source_port, reference.source_port);
        assert_eq!(exact.name, reference.name);
        assert_eq!(exact.layer, reference.layer);
        assert_eq!(exact.color, reference.color);
        assert_eq!(exact.opacity, reference.opacity);
        assert_eq!(exact.roughness, reference.roughness);
        assert_eq!(exact.metalness, reference.metalness);
        assert!(!exact.bodies.is_empty());
        assert_eq!(exact.bodies, reference.bodies);
        for (i, body) in exact.bodies.iter().enumerate() {
            assert_eq!(body.id.0, format!("{prefix}:{i}"));
        }
    }
}

#[test]
fn preparing_an_edited_graph_resolves_the_new_slider_without_stale_geometry() {
    let mut graph = g(vec![
        n("width", "input.float_slider", &[("value", PinValue::Float(2.0))]),
        n("solid", "solid.box", &[]),
        n("out", "output.viewport", &[]),
    ], &[("width", "value", "solid", "width"), ("solid", "geometry", "out", "geometry")]);
    let before = ExactDocumentEvaluator::new(&graph).unwrap().evaluate("out", "model").unwrap();
    graph.nodes[0].params.insert("value".into(), PinValue::Float(4.0));
    let after = ExactDocumentEvaluator::new(&graph).unwrap().evaluate("out", "model").unwrap();
    assert_ne!(before.bodies, after.bodies);
    assert_eq!(after.bodies, evaluate_exact_document_output(&graph, "out", "model").unwrap().bodies);
}
