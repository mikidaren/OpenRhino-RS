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
    if r.topology_path.len()>=32 || !r.topology_path.insert(node.into()) {
        return Err(bad(node,"cyclic or over-budget native topology graph"));
    }
    let result=run(r);
    r.topology_path.remove(node);
    result
}
fn ref_type(port:&str)->Option<PinType> {
    match port {"edges"=>Some(PinType::EdgeRefs),"faces"=>Some(PinType::FaceRefs),
        "vertices"=>Some(PinType::VertexRefs),_=>None}
}

fn input_refs(r:&mut Resolution<'_>,n:&NodeInstance,pin:&str)->Result<Vec<Ref>> {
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
        return references(r,&source.0,&source.1)?
            .ok_or_else(||bad(&n.id,format!("no current native {pin} source")));
    }
    // The default is an empty selection; a literal nonempty reference would
    // let a saved graph bypass the actual source identity and current topology.
    let empty=match n.params.get(pin) {
        None=>true,
        Some(PinValue::EdgeRefs(v)) if ty==PinType::EdgeRefs=>v.is_empty(),
        Some(PinValue::FaceRefs(v)) if ty==PinType::FaceRefs=>v.is_empty(),
        _=>false,
    };
    if empty { Ok(Vec::new()) } else { Err(bad(&n.id,format!("connect live native {pin}; authored IDs are not references"))) }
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

fn select(r:&mut Resolution<'_>,n:&NodeInstance,port:&str)->Result<Vec<Ref>> {
    let refs=input_refs(r,n,port)?;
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

/// Resolve only declared native reference outputs, recursively through explicit
/// selectors; distinct geometry outputs on the same node remain independent.
pub(super) fn references(r:&mut Resolution<'_>,node:&str,port:&str)->Result<Option<Vec<Ref>>> {
    let Some(n)=r.engine.node_clone(node) else{return Ok(None)};
    let is_deconstruct=n.kind=="brep.deconstruct_topology" && ref_type(port).is_some();
    let is_select=matches!((n.kind.as_str(),port),("brep.select_edges","edges")|("brep.select_faces","faces"));
    if !is_deconstruct && !is_select {return Ok(None);}
    enter(r,node,|r|if is_deconstruct {deconstruct(r,&n,port)}else{select(r,&n,port)}).map(Some)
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
