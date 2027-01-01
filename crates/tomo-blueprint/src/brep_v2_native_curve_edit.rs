//! Native curve construction and edits. Use exact kernel constructors or the
//! production CurveEdit transaction; never refit a sampled display curve.
use super::*;
use super::native_curve::{resolve_inner, NativeCurves};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCurveEditV2, KernelEntityV2, KernelLocalPlaneV2},
    session::ExactReplacementV2,
};

pub(super) fn kind(kind: &str) -> bool {
    matches!(kind,
        "curve.join_native" | "curve.offset_native" | "nurbs.rebuild_curve" | "curve.sub_curve" | "curve.fillet_corners"
        | "list.polyline_from_points" | "list.nurbs_from_points" | "nurbs.blend_curves"
    )
}

fn chart(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<KernelLocalPlaneV2> {
    let PinValue::Plane(plane) = r.input(n, "plane", PinType::Plane)? else {
        return Err(bad(&n.id, "expected a construction plane"));
    };
    Ok(KernelLocalPlaneV2 { origin: plane.origin, x_axis: plane.x_axis, y_axis: plane.y_axis, normal: plane.normal })
}

fn flag(r: &mut Resolution<'_>, n: &NodeInstance, id: &str) -> Result<bool> {
    let PinValue::Bool(value) = r.input(n, id, PinType::Bool)? else { return Err(bad(&n.id, format!("expected {id} flag"))); };
    Ok(value)
}

fn source(r: &mut Resolution<'_>, n: &NodeInstance, pin: &str, path: &mut HashSet<String>) -> Result<NativeCurves> {
    let key = (n.id.clone(), pin.into());
    if r.ambiguous.contains(&key) {
        return Err(bad(&n.id, format!("multiple wires on {pin}")));
    }
    let Some(w) = r.engine.incoming.get(&key) else { return Err(bad(&n.id, format!("connect native curves to {pin}"))); };
    let (node, port) = (w.from_node.clone(), w.from_pin.clone());
    resolve_inner(r, &node, &port, path)?.ok_or_else(|| bad(&n.id, format!("native curve required on {pin}")))
}

fn imported(curves: Vec<Curve3D>) -> Result<(KernelSessionV2, Vec<EntityIdV2>)> {
    let mut temp = KernelSessionV2::new("blueprint:curve-edit")?;
    let ids: Vec<_> = (0..curves.len()).map(|i| EntityIdV2(format!("blueprint:curve-edit:{i}"))).collect();
    temp.import_entities_atomic_at(0, ids.iter().cloned().zip(curves).map(|(id, curve)| KernelEntityV2::Curve { id, curve }).collect())?;
    Ok((temp, ids))
}

fn output(temp: &KernelSessionV2, id: &EntityIdV2) -> Result<Curve3D> {
    match temp.entity(id) {
        Some(KernelEntityV2::Curve{curve,..}) => Ok(curve.clone()),
        _ => Err(bad("native-curve-edit", "native curve edit did not return the requested curve")),
    }
}

fn rebuild(r:&mut Resolution<'_>,n:&NodeInstance,path:&mut HashSet<String>)->Result<NativeCurves>{
    let source=source(r,n,"curve",path)?;
    let count=r.input(n,"ctrl_count",PinType::Int)?.as_i64().ok_or_else(||bad(&n.id,"expected control count"))?.clamp(2,1024) as usize;
    let degree=r.input(n,"degree",PinType::Int)?.as_i64().ok_or_else(||bad(&n.id,"expected degree"))?.clamp(1,7) as usize;
    // Preserve the established node's count/degree relationship. The actual
    // native command has the same open interpolation algorithm, rather than
    // refitting a tessellated display polyline.
    let degree=degree.min(count-1);
    if source.curves.is_empty(){return Ok(source);}
    let originals=source.curves;
    let (mut temp,ids)=imported(originals.clone())?;
    let open_ids=ids.iter().zip(&originals).filter_map(|(id,c)|(!super::native_curve::is_closed(c)).then_some(id.clone())).collect::<Vec<_>>();
    if !open_ids.is_empty(){
        temp.execute(KernelCommandV2::CurveEdit{edits:vec![KernelCurveEditV2::RebuildCurves{sources:open_ids,count,degree}]})?;
    }
    let curves=ids.iter().zip(originals).map(|(id,curve)|{
        if !super::native_curve::is_closed(&curve){return output(&temp,id);}
        // The existing Blueprint node has a periodic closed-curve rebuild
        // contract. Native CAD's newer clamped seam fit is intentionally not
        // substituted for that different operation on saved closed graphs.
        let closed=match curve {
            Curve3D::Circle{frame,radius}=>tomo_nurbs::NurbsCurve::circle_on_plane(frame,radius).map_err(|e|bad(&n.id,e.to_string()))?,
            Curve3D::NurbsCurve{curve}=>curve,
            _=>return Err(bad(&n.id,"expected a native closed circle or NURBS curve")),
        };
        let fit=tomo_nurbs::nurbs_rebuild_curve(&closed,degree,count).map_err(|e|bad(&n.id,e.to_string()))?;
        Ok(Curve3D::NurbsCurve{curve:fit})
    }).collect::<Result<Vec<_>>>()?;
    Ok(NativeCurves{curves,matched:source.matched})
}
fn trim_chart(frame:Plane)->KernelLocalPlaneV2{
    KernelLocalPlaneV2{origin:frame.origin,x_axis:frame.x_axis,y_axis:frame.y_axis,normal:frame.normal}
}
fn subcurve_one(n:&NodeInstance,curve:Curve3D,t0:f64,t1:f64)->Result<Curve3D>{
    // Native NURBS restriction performs exact homogeneous knot insertion in
    // its original spatial parameter domain. The planar CAD trim command is
    // not appropriate for a general spatial spline or periodic source.
    let (chart,lo,hi)=match &curve {
        Curve3D::NurbsCurve{curve}=>{
            let (a,b)=curve.domain();
            let (from,to)=(if t0==0.{a}else{a+(b-a)*t0},if t1==1.{b}else{a+(b-a)*t1});
            return Ok(Curve3D::NurbsCurve{curve:curve.subcurve(from,to).map_err(|e|bad(&n.id,e.to_string()))?});
        }
        Curve3D::Line{start,end}=>{
            let axis=(*end-*start).normalize();
            let seed=if axis.z.abs()<0.9{Vec3::unit_z()}else{Vec3::unit_x()};
            let normal=axis.cross(seed).normalize();
            (trim_chart(Plane{origin:*start,x_axis:axis,y_axis:normal.cross(axis),normal}),0.,1.)
        }
        Curve3D::Circle{frame,..}=>(trim_chart(*frame),0.,std::f64::consts::TAU),
        Curve3D::Arc{frame,angles,..}=>(trim_chart(*frame),angles.min,angles.max),
        _=>return Err(bad(&n.id,"expected a native line, arc, circle or NURBS curve")),
    };
    let (from,to)=(if t0==0.{lo}else{lo+(hi-lo)*t0},if t1==1.{hi}else{lo+(hi-lo)*t1});
    let (mut temp,ids)=imported(vec![curve])?;
    temp.execute(KernelCommandV2::CurveEdit{edits:vec![KernelCurveEditV2::Trim2d{curve:ids[0].clone(),chart,from,to}]})?;
    output(&temp,&ids[0])
}
fn subcurve(r:&mut Resolution<'_>,n:&NodeInstance,path:&mut HashSet<String>)->Result<NativeCurves>{
    let source=source(r,n,"curve",path)?;
    let t0=r.finite_scalar(n,"t0")?;
    let t1=r.finite_scalar(n,"t1")?;
    if !(0.<=t0&&t0<t1&&t1<=1.){return Err(bad(&n.id,"Sub Curve needs 0 ≤ t0 < t1 ≤ 1"));}
    let curves=source.curves.into_iter().map(|curve|subcurve_one(n,curve,t0,t1)).collect::<Result<Vec<_>>>()?;
    Ok(NativeCurves{curves,matched:source.matched})
}

fn fillet_corners(r: &mut Resolution<'_>, n: &NodeInstance, path: &mut HashSet<String>) -> Result<NativeCurves> {
    let source = source(r, n, "curve", path)?;
    let radii = r.number_column(n, "radius")?;
    let count = longest([source.curves.len(), radii.len()]);
    let matched = source.matched || radii.is_list();
    // The original Curve/radius schema has no work-plane input. Native
    // FilletCorners uses a valid reference chart for the historical quarter
    // turns and the authored spatial incident edges for all other corners.
    let chart = trim_chart(Plane::xy());
    let mut curves = Vec::with_capacity(count);
    for i in 0..count {
        let radius = radii.item(i).ok_or_else(|| bad(&n.id, "missing fillet radius"))?;
        // Each output is the real single-curve replacement used by CAD.
        // This private evaluator session never modifies an upstream graph
        // curve or the user's document. In particular, the saved legacy
        // samples pin is intentionally not read or used to approximate it.
        let (mut temp, sources) = imported(vec![source.curves[i.min(source.curves.len()-1)].clone()])?;
        let prefix = "blueprint:fillet";
        temp.execute(KernelCommandV2::ReplaceExact { edit: ExactReplacementV2::FilletCorners {
            sources, output_prefix: prefix.into(), chart: chart.clone(), radius,
        } })?;
        curves.push(output(&temp, &EntityIdV2(format!("{prefix}:1")))?);
    }
    Ok(NativeCurves { curves, matched })
}

fn from_points(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<NativeCurves> {
    let PinValue::Vec3List(points) = r.input(n, "points", PinType::Vec3List)? else {
        return Err(bad(&n.id, "connect an ordered point list"));
    };
    let closed = flag(r, n, "closed")?;
    let curve = if n.kind == "list.polyline_from_points" {
        tomo_nurbs::NurbsCurve::polyline(&points, closed)
    } else {
        // This saved node takes control points, not interpolation points.
        // As with the original clamped/periodic evaluator, degree is capped
        // by the available control points. Samples are display-only legacy data.
        tomo_nurbs::NurbsCurve::from_control_points(&points, 3, closed)
    }.map_err(|error| bad(&n.id, error.to_string()))?;
    if curve.degree == 0 { return Err(bad(&n.id, "at least two distinct points are required")); }
    Ok(NativeCurves { curves: vec![Curve3D::NurbsCurve { curve }], matched: false })
}

fn blend(r: &mut Resolution<'_>, n: &NodeInstance, path: &mut HashSet<String>) -> Result<NativeCurves> {
    let a = source(r, n, "c0", path)?;
    let b = source(r, n, "c1", path)?;
    let matched = a.matched || b.matched;
    let g2 = flag(r, n, "g2")?;
    let bulge0 = r.finite_scalar(n, "bulge0")?;
    let bulge1 = r.finite_scalar(n, "bulge1")?;
    let count = longest([a.curves.len(), b.curves.len()]);
    let exact_nurbs = |source: &Curve3D| {
        if matches!(source, Curve3D::Ellipse { .. }) {
            // The general conversion refits an ellipse from 32 samples.
            // Do not use that approximation as exact input geometry here.
            return Err(bad(&n.id, "Blend needs a native line, arc, circle or NURBS curve"));
        }
        tomo_nurbs::brep::v2::extra_curve_ops::curve3d_to_nurbs(source)
            .map_err(|error| bad(&n.id, error.to_string()))
    };
    let curves = (0..count).map(|i| {
        let a = exact_nurbs(&a.curves[i.min(a.curves.len() - 1)])?;
        let b = exact_nurbs(&b.curves[i.min(b.curves.len() - 1)])?;
        // The authored pin direction is part of the graph contract. Do
        // not use the interactive operation's nearest-end reorientation.
        let curve = tomo_nurbs::nurbs_blend_curves(&a, &b, g2, bulge0, bulge1)
            .map_err(|error| bad(&n.id, error.to_string()))?;
        Ok(Curve3D::NurbsCurve { curve })
    }).collect::<Result<Vec<_>>>()?;
    Ok(NativeCurves { curves, matched })
}

pub(super) fn resolve(r: &mut Resolution<'_>, n: &NodeInstance, path: &mut HashSet<String>) -> Result<NativeCurves> {
    if n.kind=="nurbs.rebuild_curve"{return rebuild(r,n,path);}
    if n.kind=="curve.sub_curve"{return subcurve(r,n,path);}
    if n.kind=="curve.fillet_corners"{return fillet_corners(r,n,path);}
    if matches!(n.kind.as_str(), "list.polyline_from_points" | "list.nurbs_from_points") {
        return from_points(r, n);
    }
    if n.kind == "nurbs.blend_curves" { return blend(r, n, path); }
    let chart = chart(r, n)?;
    if n.kind == "curve.join_native" {
        let source = source(r, n, "curves", path)?;
        let closed = flag(r, n, "closed")?;
        let allow_reverse = flag(r, n, "allow_reverse")?;
        let tolerance = r.finite_scalar(n, "tolerance")?;
        let (mut temp, pieces) = imported(source.curves)?;
        let result = EntityIdV2("blueprint:joined".into());
        temp.execute(KernelCommandV2::CurveEdit { edits: vec![KernelCurveEditV2::JoinCurvesOriented {
            pieces, result: result.clone(), chart, closed, allow_reverse, tolerance,
        }] })?;
        Ok(NativeCurves { curves: vec![output(&temp, &result)?], matched: false })
    } else {
        let source = source(r, n, "curve", path)?;
        let distances = r.number_column(n, "distance")?;
        let count = longest([source.curves.len(), distances.len()]);
        if count > 256 {
            return Err(bad(&n.id, "native matched curves exceed 256 outputs"));
        }
        let matched = source.matched || distances.is_list();
        if count == 0 {
            return Ok(NativeCurves { curves: vec![], matched });
        }
        let curves = (0..count).map(|i| source.curves[i.min(source.curves.len()-1)].clone()).collect();
        let (mut temp, ids) = imported(curves)?;
        let edits = ids.iter().enumerate().map(|(i, id)| {
            let distance = distances.item(i).ok_or_else(||bad(&n.id, "missing matched offset distance"))?;
            Ok(KernelCurveEditV2::Offset2d { curve: id.clone(), chart, distance })
        }).collect::<Result<Vec<_>>>()?;
        temp.execute(KernelCommandV2::CurveEdit { edits })?;
        Ok(NativeCurves { curves: ids.iter().map(|id| output(&temp,id)).collect::<Result<Vec<_>>>()?, matched })
    }
}
