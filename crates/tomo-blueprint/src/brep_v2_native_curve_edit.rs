//! Curve edits use the existing production native CurveEdit transaction in a
//! private evaluator session. Never approximate authored curves with samples.
use super::*;
use super::native_curve::{resolve_inner, NativeCurves};
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelCurveEditV2, KernelEntityV2, KernelLocalPlaneV2};

pub(super) fn kind(kind: &str) -> bool {
    matches!(kind, "curve.join_native" | "curve.offset_native")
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

pub(super) fn resolve(r: &mut Resolution<'_>, n: &NodeInstance, path: &mut HashSet<String>) -> Result<NativeCurves> {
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
