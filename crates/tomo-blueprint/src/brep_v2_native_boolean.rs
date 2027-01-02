//! Native Boolean sets run once in an unpublished local session. The ordered
//! result keeps every actual solid; cutters and no-op tools are not outputs.
use super::*;
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{BooleanSetOpV2, KernelOutputV2},
};

fn input_bodies(r: &mut Resolution<'_>, n: &NodeInstance, pin: &str) -> Result<Vec<BrepBodyV2>> {
    let source = r.geometry_input_source(n, pin)?;
    if let Some(matched) = matched_geometry(r, &source.0, &source.1)? {
        if matched.len() > MAX_EXACT_BLUEPRINT_BODIES {
            return Err(bad(&n.id, "native input exceeds document body capacity"));
        }
        (0..matched.len()).map(|i| {
            let id = BodyId(format!("bp:list:{}:{}:{}:{i}", source.0.len(), source.0, source.1));
            matched.body(r, i, id)
        }).collect()
    } else {
        Ok(vec![r.operand_body(n, pin)?])
    }
}

/// Preserve input pin order, then every member in each input's native order.
/// The legacy mesh-combined "geometry" pin is intentionally not this result.
pub(super) fn collect(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<native_arrays::Produced> {
    let mut bodies = Vec::new();
    for pin in ["list_a", "g0", "g1", "g2", "g3", "g4", "g5", "g6", "g7"] {
        if !r.engine.incoming.contains_key(&(n.id.clone(), pin.into())) { continue; }
        let input = input_bodies(r, n, pin)?;
        if input.len() > MAX_EXACT_BLUEPRINT_BODIES.saturating_sub(bodies.len()) {
            return Err(bad(&n.id, "native collection exceeds document body capacity"));
        }
        bodies.extend(input);
    }
    Ok(native_arrays::Produced { bodies, branches: None })
}

pub(super) fn produce(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<native_arrays::Produced> {
    let operation = r.input(n, "operation", PinType::String)?;
    let PinValue::String(operation) = operation else { return Err(bad(&n.id, "invalid Boolean operation")); };
    let op = match operation.as_str() {
        "union" => BooleanSetOpV2::Union,
        "difference" => BooleanSetOpV2::Difference,
        "intersection" => BooleanSetOpV2::Intersection,
        "split" if n.kind == "solid.boolean_sets" => BooleanSetOpV2::Split,
        _ => return Err(bad(&n.id, "choose union, difference, intersection, or Sets split")),
    };
    let many = n.kind == "solid.boolean_many";
    let limit = op.operand_limit();
    let (targets, tools) = if many {
        let mut all = input_bodies(r, n, "geometry")?;
        if !(2..=limit).contains(&all.len()) {
            return Err(bad(&n.id, format!("Boolean Many requires two to {limit} native solids for this operation")));
        }
        let tools = all.split_off(1);
        (all, tools)
    } else {
        let targets = input_bodies(r, n, "a")?;
        let tools = input_bodies(r, n, "b")?;
        if targets.is_empty() || tools.is_empty() || targets.len().saturating_add(tools.len()) > limit {
            return Err(bad(&n.id, format!("Boolean Sets requires both sets, up to {limit} solids for this operation")));
        }
        (targets, tools)
    };
    let target_ids: Vec<_> = targets.iter().map(|b| b.id.clone()).collect();
    let tool_ids: Vec<_> = tools.iter().map(|b| b.id.clone()).collect();
    let command = if many {
        let operation = match op {
            BooleanSetOpV2::Union => BooleanOpV2::Union,
            BooleanSetOpV2::Difference => BooleanOpV2::Difference,
            BooleanSetOpV2::Intersection => BooleanOpV2::Intersection,
            BooleanSetOpV2::Split => return Err(bad(&n.id, "split requires Boolean Sets")),
        };
        KernelCommandV2::BooleanMany { operation, operands: target_ids.iter().chain(&tool_ids).cloned().collect() }
    } else {
        KernelCommandV2::BooleanSets { operation: op, targets: target_ids.clone(), tools: tool_ids.clone() }
    };
    let mut session = KernelSessionV2::new("blueprint:boolean_sets")?;
    session.import_bodies_atomic_at(0, targets.into_iter().chain(tools).collect())?;
    let receipt = session.execute(command)?;
    let unchanged_difference = op == BooleanSetOpV2::Difference && matches!(receipt.output, KernelOutputV2::Unchanged);
    // Split tools are native read-only objects; subtracting no material keeps
    // both original sets in the session. In all other cases the native command
    // itself owns result membership, including tools retained by containment.
    let bodies = session.entities().filter_map(|(_, e)| e.body())
        .filter(|b| (op != BooleanSetOpV2::Split || !tool_ids.contains(&b.id))
            && (!unchanged_difference || target_ids.contains(&b.id)))
        .cloned().collect();
    Ok(native_arrays::Produced { bodies, branches: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Wire;
    use tomo_nurbs::brep::v2::{command::EntityIdV2, measure::measure};

    fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
        NodeInstance { id:id.into(), kind:kind.into(), position:[0.,0.], label:None,
            params:params.iter().map(|(k,v)|(k.to_string(),v.clone())).collect() }
    }
    fn cube(id:&str, center:[f64;3], size:[f64;3]) -> NodeInstance {
        node(id,"solid.box",&[
            ("center",PinValue::Vec3(Vec3::new(center[0],center[1],center[2]))),
            ("width",PinValue::Float(size[0])),("depth",PinValue::Float(size[1])),("height",PinValue::Float(size[2])),
        ])
    }
    fn wire(a:&str,p:&str,b:&str,q:&str)->Wire {
        Wire{id:format!("{a}.{p}>{b}.{q}"),from_node:a.into(),from_pin:p.into(),to_node:b.into(),to_pin:q.into()}
    }
    fn graph(nodes:Vec<NodeInstance>,wires:Vec<Wire>)->BlueprintGraph {
        BlueprintGraph{version:"1".into(),name:"Native Boolean Sets".into(),description:String::new(),nodes,wires}
    }
    fn sets(operation:&str)->NodeInstance {
        node("result","solid.boolean_sets",&[("operation",PinValue::String(operation.into()))])
    }
    fn preview(g:&BlueprintGraph, member_count:usize)->ExactPreviewBatch {
        let p=evaluate_exact_preview_batch(g,&[ExactOutputPin{node:"result".into(),port:"geometry".into(),body:BodyId("result".into())}]).unwrap();
        assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
        assert_eq!(p.bodies.len(),member_count);
        assert_eq!(p.groups.len(),1);
        assert_eq!(p.groups[0].members.len(),member_count);
        let ids=p.bodies.iter().map(|b|&b.id).collect::<HashSet<_>>();
        assert_eq!(ids.len(),member_count);
        for b in &p.bodies {
            validate::validate(b,1e-9).unwrap();
            assert!(b.shells.iter().all(|s| s.kind != ShellKind::Open));
            assert_eq!(b.faces.iter().map(|f|&f.id).collect::<HashSet<_>>().len(),b.faces.len());
            assert_eq!(b.edges.iter().map(|e|&e.id).collect::<HashSet<_>>().len(),b.edges.len());
            assert_eq!(b.vertices.iter().map(|v|&v.id).collect::<HashSet<_>>().len(),b.vertices.len());
        }
        p
    }
    fn volumes(p:&ExactPreviewBatch)->Vec<f64> {
        let mut v=p.bodies.iter().map(|b| measure(b).unwrap().volume).collect::<Vec<_>>();
        v.sort_by(f64::total_cmp);
        v
    }
    fn assert_volumes(p:&ExactPreviewBatch,expected:&[f64]) {
        let actual=volumes(p);assert_eq!(actual.len(),expected.len());
        for (a,e) in actual.iter().zip(expected) {assert!((a-e).abs()<1e-6,"{actual:?} != {expected:?}");}
    }
    fn bake_and_reopen(g:&BlueprintGraph,p:&ExactPreviewBatch) {
        let pins=p.groups[0].members.iter().enumerate().map(|(i,id)|ExactBakePin{node:"result",port:"geometry",body:id,item:Some(i)}).collect::<Vec<_>>();
        let bodies=evaluate_exact_bake_pins(g,&pins).unwrap();
        assert_eq!(bodies,p.bodies);
        let mut doc=KernelSessionV2::new("native-boolean-bake").unwrap();
        doc.import_bodies_atomic_at(0,bodies).unwrap();
        assert_eq!(doc.history_depths(),(1,0));
        let archive=doc.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold-native-boolean",&archive).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert_eq!(cold.entities().count(),0);
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        for b in &p.bodies {assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),b);}
        if pins.len()>1 {assert!(evaluate_exact_bake_pins(g,&pins[..1]).is_err());}
    }
    fn seventeen_cutters(operation:&str, many:bool)->BlueprintGraph {
        let split=operation=="split";
        let width=if split {36.} else {40.};
        let mut nodes=vec![cube("wall",[width/2.+0.125,0.25,2.],[width,1.,4.])];
        let mut wires=Vec::new();
        let mut members=Vec::new();
        if many {members.push("wall".to_string());}
        for i in 0..17 {
            let id=format!("tool{i}");
            nodes.push(cube(&id,[0.125+2.*(i+1) as f64,0.25,2.],[1.,3.,if split {6.} else {1.}]));
            members.push(id);
        }
        let mut previous:Option<String>=None;
        for (i, group) in members.chunks(8).enumerate() {
            let id=format!("collect{i}");
            nodes.push(node(&id,"list.collect_geometry",&[]));
            if let Some(previous)=previous {wires.push(wire(&previous,"list",&id,"list_a"));}
            for (j, from) in group.iter().enumerate() {
                wires.push(wire(from,"geometry",&id,&format!("g{j}")));
            }
            previous=Some(id);
        }
        if many {
            nodes.push(node("result","solid.boolean_many",&[("operation",PinValue::String(operation.into()))]));
            wires.push(wire(&previous.unwrap(),"list","result","geometry"));
        } else {
            nodes.push(sets(operation));
            wires.push(wire("wall","geometry","result","a"));
            wires.push(wire(&previous.unwrap(),"list","result","b"));
        }
        graph(nodes,wires)
    }
    #[test]
    fn seventeen_architectural_window_cutters_have_one_atomic_bake() {
        for many in [false,true] {
            let g=seventeen_cutters("difference",many);
            let p=preview(&g,1);
            assert_volumes(&p,&[143.]); // 40×1×4 minus 17×1×1×1.
            assert_eq!(preview(&g,1).bodies,p.bodies);
            bake_and_reopen(&g,&p);
        }
    }

    #[test]
    fn seventeen_through_splitters_keep_all_thirty_five_brep_parts() {
        let g=seventeen_cutters("split",false);
        let p=preview(&g,35);
        let mut expected=vec![4.;33]; // 17 inside + 16 interior outside.
        expected.extend([6.,6.]); // two end blocks, each width 1.5.
        assert_volumes(&p,&expected);
        assert_eq!(preview(&g,35).bodies,p.bodies);
        bake_and_reopen(&g,&p);
    }

    #[test]
    fn three_different_window_and_door_cutters_on_decimal_wall() {
        let g=graph(vec![
            cube("wall",[6.15,0.73,2.],[12.,1.,4.]),
            cube("door",[2.15,0.73,1.],[1.,3.,2.]),
            cube("window1",[5.15,0.73,2.],[1.,3.,1.]),
            cube("window2",[9.15,0.73,2.],[2.,3.,1.]),
            node("collect","list.collect_geometry",&[]),sets("difference"),
        ],vec![wire("door","geometry","collect","g0"),wire("window1","geometry","collect","g1"),
            wire("window2","geometry","collect","g2"),wire("wall","geometry","result","a"),
            wire("collect","list","result","b")]);
        let p=preview(&g,1);assert_volumes(&p,&[43.]);bake_and_reopen(&g,&p);
        let q=preview(&g,1);assert_eq!(p.bodies,q.bodies);
    }
    fn partition(operation:&str)->BlueprintGraph {
        graph(vec![cube("stock",[6.15,0.73,2.],[12.,1.,4.]),cube("c1",[3.65,0.73,2.],[1.,3.,6.]),
            cube("c2",[8.65,0.73,2.],[1.,3.,6.]),node("collect","list.collect_geometry",&[]),sets(operation)],
            vec![wire("c1","geometry","collect","g0"),wire("c2","geometry","collect","g1"),
            wire("stock","geometry","result","a"),wire("collect","list","result","b")])
    }
    #[test]
    fn disconnected_difference_and_split_keep_every_native_part() {
        let g=partition("difference");let p=preview(&g,3);assert_volumes(&p,&[12.,12.,16.]);bake_and_reopen(&g,&p);
        let g=partition("split");let p=preview(&g,5);assert_volumes(&p,&[4.,4.,12.,12.,16.]);bake_and_reopen(&g,&p);
    }
    #[test]
    fn three_operand_union_and_empty_or_contained_intersection() {
        let mut g=graph(vec![cube("a",[1.,0.5,0.5],[2.,1.,1.]),cube("b",[4.,0.5,0.5],[2.,1.,1.]),
            cube("c",[2.5,0.5,0.5],[3.,1.,1.]),node("collect","list.collect_geometry",&[]),
            node("result","solid.boolean_many",&[("operation",PinValue::String("union".into()))])],
            vec![wire("a","geometry","collect","g0"),wire("b","geometry","collect","g1"),
            wire("c","geometry","collect","g2"),wire("collect","list","result","geometry")]);
        assert_volumes(&preview(&g,1),&[5.]);
        g.nodes[4].params.insert("operation".into(),PinValue::String("intersection".into()));
        assert_volumes(&preview(&g,0),&[]);
        g.nodes[0]=cube("a",[5.,5.,5.],[10.,10.,10.]);
        g.nodes[1]=cube("b",[4.5,4.5,4.5],[7.,7.,7.]);
        g.nodes[2]=cube("c",[3.5,3.5,3.5],[3.,3.,3.]);
        let p=preview(&g,1);assert_volumes(&p,&[27.]);bake_and_reopen(&g,&p);
    }
    #[test]
    fn difference_noop_and_disjoint_union_preserve_actual_members_only() {
        let mut g=graph(vec![cube("a",[1.,0.5,0.5],[2.,1.,1.]),cube("b",[4.,0.5,0.5],[2.,1.,1.]),sets("difference")],
            vec![wire("a","geometry","result","a"),wire("b","geometry","result","b")]);
        assert_volumes(&preview(&g,1),&[2.]);
        g.nodes[2].params.insert("operation".into(),PinValue::String("union".into()));
        let p=preview(&g,2);assert_volumes(&p,&[2.,2.]);bake_and_reopen(&g,&p);
    }
}
