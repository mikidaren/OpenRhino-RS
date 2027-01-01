//! True curve-valued graph outputs. Geometry-valued transform sockets preserve
//! the type of their authored source rather than promoting a display polyline
//! or treating every geometry output as a solid.
use super::*;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::session_batch_types::{BatchTargetV2, BatchTransformV2, ExtrudeSourceOutputV2, ExtrudeSourceV2},
};

#[derive(Clone)]
pub(super) struct NativeCurves {
    pub(super) curves: Vec<Curve3D>,
    pub(super) matched: bool,
}

// Collector values are ordered sequences of arena entries, not eagerly
// duplicated vectors. The resolver owns the arena for one demanded output;
// non-collector operations retain their existing native input/output API.
#[derive(Clone, Copy)]
pub(super) struct CurveValue {
    root: Option<usize>,
    matched: bool,
}

enum CurveEntry {
    Leaf(Vec<Curve3D>),
    Concat(Vec<usize>),
}

#[derive(Default)]
pub(super) struct CurveArena {
    entries: Vec<(usize, CurveEntry)>,
}

impl CurveArena {
    fn store(&mut self, value: NativeCurves) -> CurveValue {
        let root = if value.curves.is_empty() {
            None
        } else {
            let index = self.entries.len();
            self.entries.push((value.curves.len(), CurveEntry::Leaf(value.curves)));
            Some(index)
        };
        CurveValue { root, matched: value.matched }
    }

    fn concat(&mut self, parts: Vec<usize>, node: &str) -> Result<CurveValue> {
        let root = match parts.as_slice() {
            [] => None,
            [only] => Some(*only),
            _ => {
                let count = parts.iter().try_fold(0usize, |total, &index| {
                    total.checked_add(self.entries[index].0)
                }).ok_or_else(|| bad(node, "native curve occurrence count cannot be represented"))?;
                let index = self.entries.len();
                self.entries.push((count, CurveEntry::Concat(parts)));
                Some(index)
            }
        };
        Ok(CurveValue { root, matched: true })
    }

    fn len(&self, value: CurveValue) -> usize {
        value.root.map_or(0, |index| self.entries[index].0)
    }

    fn materialize(&self, value: CurveValue, node: &str) -> Result<NativeCurves> {
        let mut curves = Vec::new();
        if let Some(root) = value.root {
            curves.try_reserve_exact(self.entries[root].0)
                .map_err(|_| bad(node, "native curve output cannot be allocated"))?;
            let mut stack = vec![root];
            while let Some(index) = stack.pop() {
                match &self.entries[index].1 {
                    CurveEntry::Leaf(items) => curves.extend(items.iter().cloned()),
                    CurveEntry::Concat(parts) => stack.extend(parts.iter().rev().copied()),
                }
            }
        }
        Ok(NativeCurves { curves, matched: value.matched })
    }
}

fn transform_node(kind: &str) -> bool {
    matches!(kind, "transform.move" | "transform.rotate_z" | "transform.rotate_axis"
        | "transform.scale" | "transform.scale_xyz" | "transform.mirror")
}

enum CurveTransform {
    Move(Column<Vec3>),
    RotateScale(RotateScale),
    Mirror { origin: Column<Vec3>, normal: Column<Vec3> },
}
impl CurveTransform {
    fn read(r:&mut Resolution<'_>,n:&NodeInstance)->Result<Self> {
        Ok(match n.kind.as_str() {
            "transform.move"=>Self::Move(r.point_column(n,"offset")?),
            "transform.mirror"=>Self::Mirror{origin:r.point_column(n,"origin")?,normal:r.point_column(n,"normal")?},
            _=>Self::RotateScale(r.rotate_scale(n)?),
        })
    }
    fn len(&self)->usize{
        match self{
            Self::Move(column)=>column.len(),
            Self::RotateScale(transform)=>transform.len(),
            Self::Mirror{origin,normal}=>longest([origin.len(),normal.len()]),
        }
    }
    fn is_list(&self)->bool{
        match self{
            Self::Move(column)=>column.is_list(),
            Self::RotateScale(transform)=>transform.is_list(),
            Self::Mirror{origin,normal}=>origin.is_list()||normal.is_list(),
        }
    }
    fn operation(&self,n:&str,i:usize)->Result<BatchTransformV2>{
        let missing=||bad(n,"missing matched curve transform input");
        Ok(match self {
            Self::Move(column)=>BatchTransformV2::Move{world_displacement:column.item(i).ok_or_else(missing)?},
            Self::Mirror{origin,normal}=>BatchTransformV2::MirrorPlane{
                world_origin:origin.item(i).ok_or_else(missing)?,world_normal:normal.item(i).ok_or_else(missing)?},
            Self::RotateScale(RotateScale::Rotate{pivot,axis,degrees})=>{
                let angle=degrees.item(i).ok_or_else(missing)?;
                let angle=if angle.abs()>360.{angle%360.}else{angle};
                BatchTransformV2::RotateAngle{world_pivot:pivot.item(i).ok_or_else(missing)?,
                    world_axis:axis.item(i).ok_or_else(missing)?,radians:angle.to_radians()}
            }
            Self::RotateScale(RotateScale::Scale{pivot,factors})=>BatchTransformV2::Scale{
                world_pivot:pivot.item(i).ok_or_else(missing)?,factors:factors.item(i).ok_or_else(missing)?},
        })
    }
}

// The production mixed native transform command already knows lines, conics
// and rational NURBS, including engineering translation and arbitrary planes.
// A temporary session is only an evaluator, never the user's document.
fn apply(curve:Curve3D, transform:BatchTransformV2)->Result<Curve3D>{
    let id=EntityIdV2("blueprint:curve:source".into());
    let mut temp=KernelSessionV2::new("blueprint:curve-transform")?;
    temp.import_entities_atomic_at(0,vec![KernelEntityV2::Curve{id:id.clone(),curve}])?;
    temp.execute(KernelCommandV2::TransformBatch{targets:vec![BatchTargetV2::Entity{id:id.clone()}],transform})?;
    match temp.entity(&id){
        Some(KernelEntityV2::Curve{curve,..})=>Ok(curve.clone()),
        _=>Err(bad("curve-transform","native transform did not return a curve")),
    }
}

fn collect_curves(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<CurveValue> {
    let singles = if n.kind == "list.collect_curves_dynamic" { 8 } else { 12 };
    let mut parts = Vec::new();
    for (pin, list) in ["list_a","list_b"].into_iter().map(|p|(p.to_owned(),true))
        .chain((0..singles).map(|i|(format!("c{i}"),false))) {
        let Some((node,port))=input_address(r,n,&pin)? else {
            r.shape_source(n,&pin,if list{"curves"}else{"curve"})?;
            continue;
        };
        let value = resolve_value(r, &node, &port)?
            .ok_or_else(|| bad(&n.id, format!("{pin} expects a native curve source")))?;
        // Concatenate occurrences in authored order. Shared nonempty
        // collectors appear on each input path; empty/unary nodes fold.
        if let Some(root) = value.root {
            parts.push(root);
        }
    }
    r.curve_arena.concat(parts, &n.id)
}

// The demanded dependency resolver retains one index per completed node.
// Path-only cycle checks still distinguish shared inputs from recursion.
fn resolve_value(r: &mut Resolution<'_>, node: &str, port: &str) -> Result<Option<CurveValue>> {
    let request = (node.to_owned(), port.to_owned());
    if let Some(value) = r.curve_ready.get(&request) {
        return Ok(*value);
    }
    if r.curve_path.contains(node) {
        return Err(bad(node, "cyclic native curve graph"));
    }
    r.curve_pending = Some(request);
    Err(bad(node, "native curve dependency pending"))
}

pub(super) fn resolve_inner(r:&mut Resolution<'_>,node:&str,port:&str,_path:&mut HashSet<String>)->Result<Option<NativeCurves>>{
    resolve_value(r, node, port)?
        .map(|value| r.curve_arena.materialize(value, node))
        .transpose()
}

fn resolve_one(r:&mut Resolution<'_>,node:&str,port:&str)->Result<Option<CurveValue>>{
    let Some(n)=r.engine.node_clone(node) else{return Ok(None)};
    if visual_preview::curve_output(&n.kind,port) {
        let curve = visual_preview::curve(r, &n)?;
        return Ok(Some(r.curve_arena.store(NativeCurves { curves: vec![curve], matched: false })));
    }
    let mut path=HashSet::new();
    if port=="curves"&&matches!(n.kind.as_str(),"list.collect_curves"|"list.collect_curves_dynamic"){
        return collect_curves(r,&n).map(Some);
    }
    if port=="curve"&&super::native_curve_edit::kind(&n.kind){
        let value = super::native_curve_edit::resolve(r, &n, &mut path)?;
        return Ok(Some(r.curve_arena.store(value)));
    }
    if port!="geometry"||!transform_node(&n.kind){return Ok(None);}
    let key=(n.id.clone(),"geometry".into());
    if r.ambiguous.contains(&key){return Err(bad(node,"multiple wires supply geometry"));}
    let Some(w)=r.engine.incoming.get(&key) else{return Ok(None)};
    let source=(w.from_node.clone(),w.from_pin.clone());
    // Follow the authored carrier before computing a transform: ordinary
    // B-Rep chains must not be mistaken for native curves.
    let Some(source)=resolve_value(r,&source.0,&source.1)? else{return Ok(None)};
    let transform=CurveTransform::read(r,&n)?;
    let count=longest([r.curve_arena.len(source),transform.len()]);
    if count>256{return Err(bad(node,"native matched curves exceed 256 outputs"));}
    let matched=source.matched||transform.is_list();
    if count == 0 {
        return Ok(Some(r.curve_arena.store(NativeCurves { curves: Vec::new(), matched })));
    }
    let source = r.curve_arena.materialize(source, node)?;
    let curves=(0..count).map(|i|apply(source.curves[i.min(source.curves.len()-1)].clone(),transform.operation(node,i)?))
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(r.curve_arena.store(NativeCurves { curves, matched })))
}

pub(super) fn resolve(r:&mut Resolution<'_>,node:&str,port:&str)->Result<Option<NativeCurves>>{
    if r.curve_running{return resolve_inner(r,node,port,&mut HashSet::new());}
    let request=(node.to_owned(),port.to_owned());
    r.curve_running=true;
    r.curve_path.insert(node.into());
    let mut stack=vec![request];
    let result=(||{
        while let Some(current)=stack.last().cloned(){
            r.curve_pending=None;
            match resolve_one(r,&current.0,&current.1){
                Ok(value)=>{
                    r.curve_path.remove(&current.0);
                    stack.pop();
                    if stack.is_empty(){
                        return value.map(|value| r.curve_arena.materialize(value, node)).transpose();
                    }
                    r.curve_ready.insert(current,value);
                }
                Err(error)=>{
                    let Some(source)=r.curve_pending.take() else{return Err(error);};
                    if !r.curve_path.insert(source.0.clone()){return Err(bad(&source.0,"cyclic native curve graph"));}
                    stack.push(source);
                }
            }
        }
        Err(bad(node,"native curve dependency did not resolve"))
    })();
    r.curve_running=false;
    r.curve_pending=None;
    r.curve_path.clear();
    r.curve_ready.clear();
    r.curve_arena.entries.clear();
    result
}

fn input_address(r:&Resolution<'_>,n:&NodeInstance,pin:&str)->Result<Option<(String,String)>>{
    let key=(n.id.clone(),pin.into());
    if r.ambiguous.contains(&key){return Err(bad(&n.id,format!("multiple wires on {pin}")));}
    Ok(r.engine.incoming.get(&key).map(|w|(w.from_node.clone(),w.from_pin.clone())))
}
pub(super) fn optional(r:&mut Resolution<'_>,n:&NodeInstance,pin:&str,output:&str)->Result<Option<NativeCurves>>{
    let Some((node,port))=input_address(r,n,pin)? else {
        r.shape_source(n,pin,output)?;
        return Ok(None);
    };
    resolve(r,&node,&port)?.map(Some).ok_or_else(||bad(&n.id,format!("{pin} expects the curve output")))
}
pub(super) fn required(r:&mut Resolution<'_>,n:&NodeInstance,pin:&str)->Result<NativeCurves>{
    optional(r,n,pin,"curve")?.ok_or_else(||bad(&n.id,format!("missing exact curve on {pin}")))
}
pub(super) fn single(r:&mut Resolution<'_>,n:&NodeInstance,pin:&str)->Result<Curve3D>{
    let source=required(r,n,pin)?;
    let [curve]=source.curves.as_slice() else{return Err(bad(&n.id,format!("{pin} needs one native curve")));};
    Ok(curve.clone())
}
pub(super) fn open_section(curve:Curve3D,node:&str)->Result<tomo_nurbs::NurbsCurve>{
    if is_closed(&curve){return Err(bad(node,"this operation requires an open section"));}
    match curve {
        Curve3D::Line{start,end}=>Ok(tomo_nurbs::NurbsCurve::line(start,end)),
        Curve3D::NurbsCurve{curve}=>Ok(curve),
        Curve3D::Arc{frame,radius,angles}=>tomo_nurbs::NurbsCurve::arc_on_plane(frame,radius,angles.min.to_degrees(),angles.max.to_degrees()).map_err(|e|bad(node,e.to_string())),
        _=>Err(bad(node,"expected an open native section")),
    }
}
pub(super) fn is_closed(curve:&Curve3D)->bool{
    match curve{
        Curve3D::Circle{..}|Curve3D::Ellipse{..}=>true,
        Curve3D::NurbsCurve{curve}=>curve.closed,
        _=>false,
    }
}

fn open_body(curve:Curve3D,id:BodyId,direction:Vec3)->Result<BrepBodyV2>{
    let source=EntityIdV2("blueprint:extrude:source".into());
    // Give the input and output independent temporary IDs; only the returned
    // B-Rep's publication ID is reserved by the graph's caller.
    let output=EntityIdV2("blueprint:extrude:output".into());
    let mut temp=KernelSessionV2::new("blueprint:curve-extrude")?;
    temp.import_entities_atomic_at(0,vec![KernelEntityV2::Curve{id:source.clone(),curve}])?;
    temp.execute(KernelCommandV2::ExtrudeSourcesBatch{
        sources:vec![ExtrudeSourceOutputV2{source:ExtrudeSourceV2::Curve{id:source},entity_id:output.clone(),object_id:None}],
        world_displacement:direction,layer:None,
    })?;
    let mut body=temp.body(&output)?.clone();
    body.id=id;Ok(body)
}

fn capped_profile(curve:&Curve3D,node:&str)->Result<(RigidPlacement,PlanarProfile)>{
    Ok(match curve{
        Curve3D::Circle{frame,radius}=>(
            RigidPlacement::try_from(*frame).map_err(BrepV2Error::from)?,
            PlanarProfile{frame:Plane::xy(),outer:vec![ProfileSegment::Arc{center:[0.,0.],radius:*radius,
                start_angle:0.,sweep_angle:std::f64::consts::TAU}],holes:vec![]}),
        Curve3D::NurbsCurve{curve} if curve.closed && curve.degree==1=>{
            let points=curve.control_points.iter().map(|p|p.pos).collect::<Vec<_>>();
            // Every whole degree-one span is an actual straight segment. Use
            // its native control polygon, never sample its display tessellation.
            if points.len()<3||curve.knots.first()!=curve.knots.get(1)||
                curve.knots.last()!=curve.knots.get(curve.knots.len().saturating_sub(2))||
                curve.start_point().distance(points[0])>1e-9||curve.end_point().distance(points[0])>1e-9{
                return Err(bad(node,"the closed native line chain must have a real closed seam"));
            }
            closed_polyline_profile(&points,1e-9)?
        }
        _=>return Err(bad(node,"capped extrusion needs a certified closed native circle or planar line chain; turn Cap off for an open sheet")),
    })
}
fn extrude_body(n:&NodeInstance,curve:Curve3D,capped:bool,direction:Vec3,id:BodyId)->Result<BrepBodyV2>{
    if !capped||!is_closed(&curve){return open_body(curve,id,direction);}
    let (placement,profile)=capped_profile(&curve,&n.id)?;
    let frame=placement.frame();
    let local=Vec3::new(direction.dot(frame.x_axis),direction.dot(frame.y_axis),direction.dot(frame.normal));
    let mut body=sweep_extrude::create_extrude_profile(id,&profile,local,1e-9)?;
    body.placement=placement;
    validate::validate(&body,1e-9)?;
    Ok(body)
}

fn capped(r:&mut Resolution<'_>,n:&NodeInstance)->Result<bool>{
    Ok(n.kind!="solid.extrude"||r.input(n,"cap",PinType::Bool)?.as_bool()==Some(true))
}
// Retain the historical exact untransformed rectangle, circle, rectangle on
// plane and closed polyline authoring constructors. The generic path is for
// true transformed/new curves or matched direction columns.
fn old_profile(r:&mut Resolution<'_>,n:&NodeInstance)->Result<bool>{
    let Some((node,port))=input_address(r,n,"curve")? else{return Ok(true)};
    let Some(source)=r.engine.node_clone(&node) else{return Ok(true)};
    if port!="curve"{return Ok(false);}
    Ok(match source.kind.as_str(){
        "curve.rectangle"|"curve.rectangle_plane"|"curve.circle"=>true,
        "curve.polyline"=>r.input(&source,"closed",PinType::Bool)?.as_bool()==Some(true),
        _=>false,
    })
}
pub(super) fn scalar_extrusion(r:&mut Resolution<'_>,n:&NodeInstance,id:BodyId)->Result<Option<BrepBodyV2>>{
    let direction=r.point_column(n,"direction")?;
    if !direction.is_list()&&old_profile(r,n)?{return Ok(None);}
    let input=required(r,n,"curve")?;
    if input.matched||direction.is_list(){return Err(bad(&n.id,"select the complete matched native extrusion output"));}
    let curve=input.curves.into_iter().next().ok_or_else(||bad(&n.id,"missing native extrusion profile"))?;
    let direction=direction.item(0).ok_or_else(||bad(&n.id,"missing extrusion direction"))?;
    Ok(Some(extrude_body(n,curve,capped(r,n)?,direction,id)?))
}
pub(super) fn matched_extrusion(r:&mut Resolution<'_>,n:&NodeInstance)->Result<Option<native_arrays::Produced>>{
    let direction=r.point_column(n,"direction")?;
    if !direction.is_list()&&old_profile(r,n)?{return Ok(None);}
    let input=required(r,n,"curve")?;
    if !input.matched&&!direction.is_list(){return Ok(None);}
    let count=longest([input.curves.len(),direction.len()]);
    if count>256{return Err(bad(&n.id,"matched native extrusions exceed 256 bodies"));}
    let capped=capped(r,n)?;
    let bodies=(0..count).map(|i|extrude_body(n,input.curves[i.min(input.curves.len()-1)].clone(),capped,
        direction.item(i).ok_or_else(||bad(&n.id,"missing extrusion direction"))?,
        BodyId(format!("blueprint:curve:extrude:{i}")))).collect::<Result<Vec<_>>>()?;
    Ok(Some(native_arrays::Produced{bodies,branches:None}))
}

#[cfg(test)]
mod curve_arena_tests {
    use super::*;

    #[test]
    fn memoized_curve_occurrence_count_is_checked_without_expanding_the_tree() {
        let mut arena = CurveArena::default();
        let value = arena.store(NativeCurves {
            curves: vec![Curve3D::Line {start: Vec3::zero(), end: Vec3::unit_x()}],
            matched: false,
        });
        let mut root = value.root.unwrap();
        for _ in 1..usize::BITS {
            root = arena.concat(vec![root, root], "repeat").unwrap().root.unwrap();
        }
        assert_eq!(arena.entries.len(), usize::BITS as usize);
        assert!(arena.concat(vec![root, root], "overflow").is_err());
        assert_eq!(arena.entries.len(), usize::BITS as usize);
    }
}
