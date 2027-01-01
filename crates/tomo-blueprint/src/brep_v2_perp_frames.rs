//! Graph-local exact curve sampling. Never use display polylines or put axes
//! into the point preview; Vector Display consumes the three direction lists.
use super::{bad, finite_point, native_curve, number, Curve3D, NodeInstance, PinValue, Resolution, Result};
use tomo_nurbs::brep::v2::extra_curve_ops::curve3d_to_nurbs;

pub(super) fn resolve(r: &mut Resolution<'_>, node: &NodeInstance) -> Result<()> {
    // Same existing Perp Frames count range as its legacy evaluator. Reject an
    // invalid authored count rather than silently changing the station count.
    let count = number(&r.input_value(node, "count")?)
        .filter(|n| n.fract() == 0.0 && (0.0..=1024.0).contains(n))
        .ok_or_else(|| bad(&node.id, "Perp Frames needs an integer count from 0 to 1024"))? as usize;
    let source = native_curve::required(r, node, "curve")?;
    if source.matched {
        return Err(bad(&node.id, "Perp Frames expects one curve; lists require separate frame branches"));
    }
    let [curve] = source.curves.as_slice() else {
        return Err(bad(&node.id, "Perp Frames needs one native curve"));
    };
    // The generic native conversion interpolates ellipses. Use the exact
    // rational ellipse constructor here, so every station stays on its rail.
    let curve = match curve {
        Curve3D::Ellipse { frame, radius_x, radius_y } =>
            tomo_nurbs::nurbs_ellipse(*frame, *radius_x, *radius_y)
                .map_err(|e| bad(&node.id, e.to_string()))?,
        _ => curve3d_to_nurbs(curve).map_err(|e| bad(&node.id, e.to_string()))?,
    };
    let (lo, hi) = curve.domain();
    // The shared form-finding evaluator can carry a previous tangent across a
    // vanishing derivative. The exact bridge must not present that guessed
    // direction as a true local axis. Only actual sampled regularity matters.
    for i in 0..count {
        let u = if count == 1 { lo } else { lo + (hi - lo) * i as f64 / (count - 1) as f64 };
        let tangent = curve.tangent(u);
        if !finite_point(tangent) || tangent.length() == 0.0 {
            return Err(bad(&node.id, "Perp Frames has no curve tangent at a sampled station"));
        }
    }
    let frames = tomo_nurbs::nurbs_perp_frames(&curve, count);
    if frames.len() != count || frames.iter().any(|f| {
        !finite_point(f.origin) || !finite_point(f.tangent) ||
            !finite_point(f.normal) || !finite_point(f.binormal)
    }) {
        return Err(bad(&node.id, "Perp Frames produced non-finite or incomplete stations"));
    }
    for (port, points) in [
        ("points", frames.iter().map(|f| f.origin).collect()),
        ("tangents", frames.iter().map(|f| f.tangent).collect()),
        ("normals", frames.iter().map(|f| f.normal).collect()),
        ("binormals", frames.iter().map(|f| f.binormal).collect()),
    ] {
        r.engine.cache.insert((node.id.clone(), port.into()), PinValue::Vec3List(points));
    }
    Ok(())
}
