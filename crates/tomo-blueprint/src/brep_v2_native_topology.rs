//! Topology selectors resolve current native graph results, never display IDs
//! or authored string literals. Pure feature evaluation operates in a private
//! native session; the document sees only an explicit Bake of the final bodies.
use super::*;
use crate::NativeTopologyReference;
use tomo_nurbs::brep::v2::{
    command::{ChamferEdgeMemberV2, EdgeTargetV2, EntityIdV2, FilletEdgeMemberV2,
        ShellBoundaryV2, ShellSolidMemberV2},
    edit_subobject::extract_face, EdgeId, FaceId, Orientation, ShellId, Surface3D,
};

type Source = (String, String);
type Ref = NativeTopologyReference;

// Materialize each current source only once. For a matched list, the item index
// refers to its original member order (including the flattened tree ranges).
fn ensure_source(r:&mut Resolution<'_>, n:&NodeInstance)->Result<Source> {
    let source=r.geometry_input_source(n,"geometry")?;
    if r.topology_sources.contains_key(&source) { return Ok(source); }
    let inserted=r.geometry_path.insert(n.id.clone());
    let result=(|| {
        let matched=matched_geometry(r,&source.0,&source.1)?;
        let (mut bodies,branches)=if let Some(matched)=matched {
            if matched.len()>256 { return Err(bad(&n.id,"native topology input exceeds 256 bodies")); }
            let branches=matched.tree_branches();
            let bodies=(0..matched.len()).map(|i|matched.body(r,i,BodyId(format!("topology:source:{i}"))))
                .collect::<Result<Vec<_>>>()?;
            (bodies,branches)
        } else { (vec![r.operand_body(n,"geometry")?],None) };
        // The temporary native session requires a unique body ID per member.
        for (i,b) in bodies.iter_mut().enumerate(){ b.id=BodyId(format!("topology:source:{i}")); }
        Ok(native_arrays::Produced {bodies,branches})
    })();
    if inserted { r.geometry_path.remove(&n.id); }
    r.topology_sources.insert(source.clone(),result?);
    Ok(source)
}

fn source_ref<'a>(r:&'a Resolution<'_>, reference:&Ref)->Result<&'a BrepBodyV2> {
    r.topology_sources.get(&(reference.source_node.clone(),reference.source_port.clone()))
        .and_then(|p|p.bodies.get(reference.item))
        .ok_or_else(||bad(&reference.source_node,"native topology source member no longer exists"))
}
/// Read-only evaluator for the visual preview adapter. A reference is valid
/// only after the current graph has resolved it through `references`.
pub(super) fn reference_body(r:&mut Resolution<'_>, reference:&Ref)->Result<BrepBodyV2> {
    source_ref(r,reference).cloned()
}

fn enter<T>(r:&mut Resolution<'_>, node:&str, run:impl FnOnce(&mut Resolution<'_>)->Result<T>)->Result<T> {
    if !r.topology_path.insert(node.into()) {
        return Err(bad(node,"cyclic native topology graph"));
    }
    let result=run(r);
    r.topology_path.remove(node);
    result
}
fn ref_type(port:&str)->Option<PinType> {
    match port {"edges"=>Some(PinType::EdgeRefs),"faces"=>Some(PinType::FaceRefs),
        "vertices"=>Some(PinType::VertexRefs),_=>None}
}

fn input_ref_address(r:&Resolution<'_>,n:&NodeInstance,pin:&str)->Result<Option<Source>> {
    let ty=ref_type(pin).ok_or_else(||bad(&n.id,"unknown native topology pin"))?;
    let key=(n.id.clone(),pin.into());
    if r.ambiguous.contains(&key) { return Err(bad(&n.id,format!("multiple wires supply {pin}"))); }
    if let Some(w)=r.engine.incoming.get(&key) {
        let source=(w.from_node.clone(),w.from_pin.clone());
        let declared=r.engine.node_clone(&source.0).and_then(|n|
            r.engine.catalog.get(&n.kind).and_then(|spec|spec.outputs.iter().find(|p|p.id==source.1))
                .map(|p|p.pin_type));
        if declared!=Some(ty) {
            return Err(bad(&n.id,format!("connect a native {pin} reference output")));
        }
        return Ok(Some(source));
    }
    // The default is an empty selection; a literal nonempty reference would
    // let a saved graph bypass the actual source identity and current topology.
    let empty=match n.params.get(pin) {
        None=>true,
        Some(PinValue::EdgeRefs(v)) if ty==PinType::EdgeRefs=>v.is_empty(),
        Some(PinValue::FaceRefs(v)) if ty==PinType::FaceRefs=>v.is_empty(),
        _=>false,
    };
    if empty { Ok(None) } else { Err(bad(&n.id,format!("connect live native {pin}; authored IDs are not references"))) }
}

fn input_refs(r:&mut Resolution<'_>,n:&NodeInstance,pin:&str)->Result<Vec<Ref>> {
    let Some(source) = input_ref_address(r, n, pin)? else {
        return Ok(Vec::new());
    };
    references(r, &source.0, &source.1)?
        .ok_or_else(|| bad(&n.id, format!("no current native {pin} source")))
}

fn deconstruct(r:&mut Resolution<'_>,n:&NodeInstance,port:&str)->Result<Vec<Ref>> {
    let source=ensure_source(r,n)?;
    let mut refs=Vec::new();
    for (item,body) in r.topology_sources[&source].bodies.iter().enumerate() {
        let ids:Vec<&String>=match port {
            "edges"=>body.edges.iter().map(|r|&r.id.0).collect(),
            "faces"=>body.faces.iter().map(|r|&r.id.0).collect(),
            "vertices"=>body.vertices.iter().map(|r|&r.id.0).collect(),
            _=>return Err(bad(&n.id,"unknown native topology output")),
        };
        refs.extend(ids.into_iter().map(|id|Ref{source_node:source.0.clone(),source_port:source.1.clone(),
            item,topology_id:id.clone()}));
    }
    Ok(refs)
}

fn vector_on_ref(r:&Resolution<'_>,reference:&Ref,port:&str)->Result<Option<Vec3>> {
    let b=source_ref(r,reference)?;
    let vector=if port=="edges" {
        let e=b.edges.iter().find(|e|e.id.0==reference.topology_id)
            .ok_or_else(||bad(&reference.source_node,"native edge no longer exists"))?;
        match e.curve { Curve3D::Line{start,end}=>Some(end-start), _=>None }
    } else {
        let f=b.faces.iter().find(|f|f.id.0==reference.topology_id)
            .ok_or_else(||bad(&reference.source_node,"native face no longer exists"))?;
        match f.surface { Surface3D::Plane{frame}=>Some(if f.orientation==Orientation::Forward {frame.normal} else {-frame.normal}),_=>None }
    };
    vector.map(|v|b.placement.world_vector(v).map_err(BrepV2Error::from).map_err(ExactNodeError::from)).transpose()
}

fn select(r:&mut Resolution<'_>,n:&NodeInstance,port:&str,refs:Vec<Ref>)->Result<Vec<Ref>> {
    let raw=r.input(n,"indices",PinType::FloatList)?;
    let values=if let PinValue::FloatList(v)=raw {v} else {vec![number(&raw).ok_or_else(||bad(&n.id,"indices must be numbers"))?]};
    let indices=values.iter().map(|&i| {
        if i>=0. && i.fract()==0. && i<=usize::MAX as f64 {Ok(i as usize)}
        else {Err(bad(&n.id,"indices must be zero-based nonnegative integers"))}
    }).collect::<Result<Vec<_>>>()?;
    let direction=r.point(n,"direction")?;
    let axis=if direction==Vec3::zero(){None}else{
        let length=direction.length();
        if !length.is_finite() || length==0. {return Err(bad(&n.id,"invalid selection direction"));}
        Some(direction*(1./length))
    };
    let mut selected=Vec::new();
    let mut seen=HashSet::new();
    let same_member=|a:&Ref,b:&Ref|a.source_node==b.source_node && a.source_port==b.source_port && a.item==b.item;
    for group in refs.chunk_by(same_member) {
        let candidates=if indices.is_empty() { group.iter().collect::<Vec<_>>() } else {
            indices.iter().map(|&i|group.get(i).ok_or_else(||
                bad(&n.id,format!("index {i} is outside native member {}'s input list",group[0].item))))
                .collect::<Result<Vec<_>>>()?
        };
        for reference in candidates {
            if let Some(axis)=axis {
                let Some(vector)=vector_on_ref(r,reference,port)? else {continue};
                let length=vector.length();
                if length==0. || !length.is_finite() {continue;}
                let direction=vector*(1./length);
                if axis.cross(direction).length()>1e-6 || (port=="faces" && axis.dot(direction)<0.) {continue;}
            }
            if seen.insert(reference.clone()) {selected.push(reference.clone());}
        }
    }
    Ok(selected)
}

/// Resolve only declared native reference outputs. A selector has one typed
/// reference-list input; trace that chain explicitly and apply filters in
/// reverse order against the original native member references. Keep every
/// traced node active during body resolution so cycles through native feature
/// inputs are detected as well as cycles within the selector chain.
pub(super) fn references(r:&mut Resolution<'_>,node:&str,port:&str)->Result<Option<Vec<Ref>>> {
    let mut current = (node.to_owned(), port.to_owned());
    let mut entered = Vec::new();
    let mut selectors: Vec<(NodeInstance, String)> = Vec::new();
    let result = (|| {
        let mut refs = loop {
            let supported = r.engine.node_clone(&current.0).and_then(|n| {
                let is_deconstruct = n.kind == "brep.deconstruct_topology" && ref_type(&current.1).is_some();
                let is_select = matches!((n.kind.as_str(), current.1.as_str()),
                    ("brep.select_edges", "edges") | ("brep.select_faces", "faces"));
                (is_deconstruct || is_select).then_some((n, is_deconstruct))
            });
            let Some((n, is_deconstruct)) = supported else {
                if let Some((consumer, pin)) = selectors.last() {
                    return Err(bad(&consumer.id, format!("no current native {pin} source")));
                }
                return Ok(None);
            };
            if !r.topology_path.insert(n.id.clone()) {
                return Err(bad(&n.id, "cyclic native topology graph"));
            }
            entered.push(n.id.clone());
            if is_deconstruct {
                let refs = deconstruct(r, &n, &current.1)?;
                r.topology_path.remove(&n.id);
                entered.pop();
                break refs;
            }
            let source = input_ref_address(r, &n, &current.1)?;
            selectors.push((n, current.1));
            let Some(source) = source else {
                break Vec::new();
            };
            current = source;
        };
        for (n, pin) in selectors.into_iter().rev() {
            refs = select(r, &n, &pin, refs)?;
            // Unwind the active path just as each previously recursive
            // selector returned; completed dependencies are no longer active.
            r.topology_path.remove(&n.id);
            entered.pop();
        }
        Ok(Some(refs))
    })();
    for id in entered {
        r.topology_path.remove(&id);
    }
    result
}

fn face_id(n:&NodeInstance,b:&BrepBodyV2,ordinal:usize)->FaceId {
    // Names are stable across preview and bake, scoped to the emitting body.
    let base=format!("blueprint:feature:{}:{}:{ordinal}",n.id.len(),n.id);
    let mut id=FaceId(base.clone());
    let mut i=0;
    while b.faces.iter().any(|f|f.id==id) {i+=1;id=FaceId(format!("{base}:{i}"));}
    id
}

fn edit(r:&mut Resolution<'_>,n:&NodeInstance)->Result<native_arrays::Produced> {
    let source=ensure_source(r,n)?;
    let is_shell=n.kind=="solid.shell_openings_exact";
    let port=if is_shell {"faces"}else{"edges"};
    let refs=input_refs(r,n,port)?;
    // Every requested reference must come from the same actual graph output;
    // same local IDs on a different box are not valid selections.
    if refs.iter().any(|reference|reference.source_node!=source.0 || reference.source_port!=source.1) {
        return Err(bad(&n.id,"topology references must belong to this same geometry source"));
    }
    let input=&r.topology_sources[&source];
    let bodies=input.bodies.clone();
    let branches=input.branches.clone();
    if bodies.is_empty() || refs.is_empty() && !is_shell {
        return Ok(native_arrays::Produced {bodies,branches});
    }
    let mut by_item=vec![Vec::<String>::new();bodies.len()];
    for reference in refs {
        let list=by_item.get_mut(reference.item).ok_or_else(||bad(&n.id,"selected source member no longer exists"))?;
        if !list.contains(&reference.topology_id){list.push(reference.topology_id);}
    }
    let cmd=if is_shell {
        let thickness=r.dim(n,"thickness")?;
        let members=bodies.iter().zip(&by_item).enumerate().map(|(i,(b,faces))|{
            let mut id=ShellId(format!("blueprint:inner:{}:{}:{i}",n.id.len(),n.id));
            while b.shells.iter().any(|s|s.id==id){id.0.push('_');}
            let boundary=if faces.is_empty(){ShellBoundaryV2::Sealed{void_shell:id}}else{
                ShellBoundaryV2::Open{opening_faces:faces.iter().cloned().map(FaceId).collect()}
            };
            ShellSolidMemberV2{body:b.id.clone(),inward_thickness:thickness,boundary}
        }).collect();
        KernelCommandV2::ShellSolids{members}
    } else if n.kind=="solid.fillet_edges_exact" {
        let radius=r.dim(n,"radius")?;
        let members=bodies.iter().zip(&by_item).flat_map(|(b,ids)|ids.iter().enumerate().map(move|(i,id)|
            FilletEdgeMemberV2{target:EdgeTargetV2{body:b.id.clone(),edge:EdgeId(id.clone())},
                radius,new_face:face_id(n,b,i)})).collect();
        KernelCommandV2::FilletEdges{members}
    } else {
        let distance=r.dim(n,"distance")?;
        let members=bodies.iter().zip(&by_item).flat_map(|(b,ids)|ids.iter().enumerate().map(move|(i,id)|
            ChamferEdgeMemberV2{target:EdgeTargetV2{body:b.id.clone(),edge:EdgeId(id.clone())},
                distance,new_face:face_id(n,b,i)})).collect();
        KernelCommandV2::ChamferEdges{members}
    };
    let ids=bodies.iter().map(|b|EntityIdV2::from(&b.id)).collect::<Vec<_>>();
    let mut temp=KernelSessionV2::new("blueprint:topology-features")?;
    temp.import_bodies_atomic_at(0,bodies)?;
    temp.execute(cmd)?;
    let bodies=ids.iter().map(|id|temp.body(id).cloned().map_err(ExactNodeError::from)).collect::<Result<Vec<_>>>()?;
    Ok(native_arrays::Produced {bodies,branches})
}

fn extract(r:&mut Resolution<'_>,n:&NodeInstance)->Result<native_arrays::Produced> {
    let refs=input_refs(r,n,"faces")?;
    if refs.len()>256 {return Err(bad(&n.id,"extracted native face list exceeds 256 bodies"));}
    let bodies=refs.iter().enumerate().map(|(i,reference)|{
        let source=reference_body(r,reference)?;
        Ok(extract_face(&source,&FaceId(reference.topology_id.clone()),BodyId(format!("extract:face:{i}")),Vec3::zero(),1e-9)?)
    }).collect::<Result<Vec<_>>>()?;
    Ok(native_arrays::Produced {bodies,branches:None})
}

pub(super) fn produce(r:&mut Resolution<'_>,n:&NodeInstance)->Result<native_arrays::Produced> {
    enter(r,&n.id,|r|if n.kind=="brep.extract_faces"{extract(r,n)}else{edit(r,n)})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Wire;

    fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
        NodeInstance {
            id: id.into(), kind: kind.into(), position: [0.; 2], label: None,
            params: params.iter().map(|(k,v)| (k.to_string(),v.clone())).collect(),
        }
    }
    fn wire(a: &str, p: &str, b: &str, q: &str) -> Wire {
        Wire {
            id: format!("{a}:{p}/{b}:{q}"), from_node: a.into(), from_pin: p.into(),
            to_node: b.into(), to_pin: q.into(),
        }
    }

    fn graph(depth: usize, faces: bool) -> (BlueprintGraph, String) {
        let port = if faces { "faces" } else { "edges" };
        let selector = if faces { "brep.select_faces" } else { "brep.select_edges" };
        let edit = if faces { "brep.extract_faces" } else { "solid.chamfer_edges_exact" };
        let mut graph = BlueprintGraph {
            version: "1".into(), name: "native topology selector chain".into(),
            description: String::new(),
            nodes: vec![
                node("box","solid.box",&[
                    ("width",PinValue::Float(4.)), ("depth",PinValue::Float(3.)),
                    ("height",PinValue::Float(2.)),
                ]),
                node("topology","brep.deconstruct_topology",&[]),
                node("edit",edit,if faces { &[] } else { &[("distance",PinValue::Float(0.2))] }),
            ],
            wires: vec![wire("box","geometry","topology","geometry")],
        };
        if !faces { graph.wires.push(wire("box","geometry","edit","geometry")); }
        let mut prev = "topology".to_owned();
        for i in 0..depth {
            let id = format!("selector-{i}");
            let direction = if i == 0 { Vec3::unit_z() } else { Vec3::zero() };
            graph.nodes.push(node(&id,selector,&[("direction",PinValue::Vec3(direction))]));
            graph.wires.push(wire(&prev,port,&id,port));
            prev = id;
        }
        graph.wires.push(wire(&prev,port,"edit",port));
        (graph, prev)
    }
    fn pin(node: &str, port: &str, body: &str) -> ExactOutputPin {
        ExactOutputPin{node:node.into(),port:port.into(),body:BodyId(body.into())}
    }

    #[test]
    fn exact_native_topology_deep_edge_selectors_match_real_native_chamfer() {
        let (shallow, shallow_end) = graph(1, false);
        let (deep, deep_end) = graph(350, false);
        let expected = evaluate_exact_topology_refs(&shallow,&shallow_end,"edges").unwrap();
        let actual = evaluate_exact_topology_refs(&deep,&deep_end,"edges").unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual.len(), 4);
        assert!(actual.iter().all(|r| r.source_node=="box" && r.source_port=="geometry" && r.item==0));
        let p = evaluate_exact_preview_batch(&deep,&[pin(&deep_end,"edges","selection")]).unwrap();
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        let ExactPreviewVisualValue::Topology{members,..}=&p.visuals[0].value else {panic!("expected native references")};
        assert_eq!(members.len(),1);
        assert_eq!(members[0].topology_ids, actual.iter().map(|r|r.topology_id.clone()).collect::<Vec<_>>());

        let expected = evaluate_exact_preview_batch(&shallow,&[pin("edit","geometry","preview")]).unwrap();
        let actual = evaluate_exact_preview_batch(&deep,&[pin("edit","geometry","preview")]).unwrap();
        assert!(actual.diagnostics.is_empty(), "{:?}", actual.diagnostics);
        assert_eq!(actual.bodies, expected.bodies);
        let body = &actual.bodies[0];
        validate::validate(body,1e-9).unwrap();
        assert!((tomo_nurbs::brep::v2::measure::measure(body).unwrap().volume-23.84).abs()<1e-9);
        let id = BodyId("baked-chamfer".into());
        let baked = evaluate_exact_bake_pins(&deep,&[ExactBakePin{
            node:"edit",port:"geometry",body:&id,item:Some(0),
        }]).unwrap();
        let mut document = KernelSessionV2::new("native topology").unwrap();
        document.import_bodies_atomic_at(0,baked.clone()).unwrap();
        assert_eq!(document.body(&EntityIdV2::from(&id)).unwrap(),&baked[0]);
        document.execute(KernelCommandV2::Undo{}).unwrap();
        assert_eq!(document.entities().count(),0);
        document.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(document.body(&EntityIdV2::from(&id)).unwrap(),&baked[0]);
    }

    #[test]
    fn exact_native_topology_deep_face_selectors_match_and_cycles_are_isolated() {
        let (shallow, shallow_end) = graph(1, true);
        let (mut deep, deep_end) = graph(40, true);
        let expected = evaluate_exact_topology_refs(&shallow,&shallow_end,"faces").unwrap();
        assert_eq!(expected.len(),1);
        assert_eq!(evaluate_exact_topology_refs(&deep,&deep_end,"faces").unwrap(),expected);
        let a = evaluate_exact_preview_batch(&shallow,&[pin("edit","geometry","sheet")]).unwrap();
        let b = evaluate_exact_preview_batch(&deep,&[pin("edit","geometry","sheet")]).unwrap();
        assert!(b.diagnostics.is_empty(), "{:?}", b.diagnostics);
        assert_eq!(a.bodies,b.bodies);
        assert_eq!(b.bodies[0].shells[0].kind,ShellKind::Open);
        deep.wires.iter_mut().find(|w|w.to_node=="selector-0").unwrap().from_node=deep_end.clone();
        let e = evaluate_exact_topology_refs(&deep,&deep_end,"faces").unwrap_err();
        assert!(e.to_string().contains("cyclic native topology graph"), "{e}");
        let p = evaluate_exact_preview_batch(&deep,&[
            pin("edit","geometry","cyclic"),pin("box","geometry","healthy"),
        ]).unwrap();
        assert_eq!(p.bodies.len(),1);
        assert_eq!(p.bodies[0].id,BodyId("healthy".into()));
        assert_eq!(p.diagnostics.len(),1);

        let (mut through_body, _) = graph(40,false);
        // The feature's selected references may not depend on its own result.
        through_body.wires.iter_mut().find(|w|w.to_node=="topology").unwrap().from_node="edit".into();
        let p = evaluate_exact_preview_batch(&through_body,&[
            pin("edit","geometry","cyclic"),pin("box","geometry","healthy"),
        ]).unwrap();
        assert_eq!(p.bodies.len(),1);
        assert_eq!(p.bodies[0].id,BodyId("healthy".into()));
        assert_eq!(p.diagnostics.len(),1);
        assert!(p.diagnostics[0].message.contains("cyclic"),"{:?}",p.diagnostics);
    }
}
