//! Exact full-isoparametric cap on a positive polynomial heightfield.
use super::*;
use crate::brep::v2::sweep_extrude::create_heightfield_solid;
/// Preserves the actual natural iso curve; the scratch call below allocates
/// consistent loops/IDs/exterior wall supports, not a geometric result.
/// No temporary affine roof or chord edge survives into the returned candidate.
pub(super) fn curved_child(
    id: BodyId,
    roof: NurbsSurface,
    frame: Plane,
    axis: &IsoAxis,
    low: bool,
    t: f64,
) -> R<BrepBodyV2> {
    let [nu, nv] = [roof.num_u, roof.num_v];
    let [pu, pv] = [roof.degree_u, roof.degree_v];
    let bezier = |k: &[f64], p: usize| {
        (1..=16).contains(&p)
            && k.len() == 2 * (p + 1)
            && k[..=p].iter().all(|&x| x == 0.)
            && k[p + 1..].iter().all(|&x| x == 1.)
    };
    if nu != pu + 1
        || nv != pv + 1
        || nu.checked_mul(nv) != Some(roof.control_points.len())
        || !bezier(&roof.knots_u, pu)
        || !bezier(&roof.knots_v, pv)
        || !roof
            .control_points
            .iter()
            .all(|c| c.weight == 1. && c.pos.z > t)
    {
        return Err(unsupported(
            "requires a bounded positive polynomial Bézier heightfield",
        ));
    }
    let end = roof.control_points.last().unwrap().pos;
    let u = matches!(axis, IsoAxis::U);
    let indices = if u {
        let i = if low { nu - 1 } else { 0 };
        (0..nv).map(|j| i * nv + j).collect::<Vec<_>>()
    } else {
        let j = if low { nv - 1 } else { 0 };
        (0..nu).map(|i| i * nv + j).collect::<Vec<_>>()
    };
    let [p, q] = [indices[0], *indices.last().unwrap()].map(|i| roof.control_points[i].pos);
    let del =
        add(q.z, -p.z).ok_or_else(|| unsupported("cap endpoints cannot be differenced exactly"))?;
    let degree = (indices.len() - 1) as f64;
    let mut allocator = roof.clone();
    let mut curved = false;
    for (j, &i) in indices.iter().enumerate() {
        let h = roof.control_points[i].pos.z;
        if h < p.z.min(q.z) || h > p.z.max(q.z) {
            return Err(unsupported(
                "curved heightfield cap extrema must be certified by its true endpoints",
            ));
        }
        // Straightened temporary eave is solely for reusing the rectangular
        // shell topology factory and its verification of the other eaves.
        let sum = mul(del, j as f64).ok_or_else(|| unsupported("cap reference degree product"))?;
        let step = sum / degree;
        if mul(step, degree) != Some(sum) {
            return Err(unsupported("cap reference degree division is not exact"));
        }
        let h0 =
            add(p.z, step).ok_or_else(|| unsupported("nonrepresentable cap reference height"))?;
        curved |= h != h0;
        allocator.control_points[i].pos.z = h0;
    }
    if !curved {
        return Err(unsupported("requires a genuinely curved eave"));
    }
    let mut body = create_heightfield_solid(id, frame, end.x, end.y, &allocator, t)?;
    let roof_id = one(&body.faces, |f| {
        matches!(f.surface, Surface3D::NurbsSurface { .. })
    })?
    .id
    .clone();
    let n = if u { Vec3::unit_x() } else { Vec3::unit_y() };
    let cap = one(&body.faces, |f| {
        plane_normal(f) == Some(if low { n } else { -n })
    })?
    .clone();
    let Surface3D::Plane { frame: chart } = cap.surface else {
        unreachable!()
    };
    let roof_ring = one(&body.loops, |r| {
        Some(&r.id)
            == one(&body.faces, |f| f.id == roof_id)
                .ok()
                .and_then(|f| f.outer_loop.as_ref())
    })?;
    let cap_ring = one(&body.loops, |r| Some(&r.id) == cap.outer_loop.as_ref())?;
    let cap_use = one(&body.coedges, |c| {
        cap_ring.coedges.contains(&c.id)
            && c.twin
                .as_ref()
                .is_some_and(|twin| roof_ring.coedges.contains(twin))
    })?
    .clone();
    let roof_use = one(&body.coedges, |c| Some(&c.id) == cap_use.twin.as_ref())?;
    let rail = edge(&body, &cap_use)?.clone();
    if roof_use.edge != rail.id
        || roof_use.twin.as_ref() != Some(&cap_use.id)
        || roof_use.orientation == cap_use.orientation
        || rail.domain != UNIT
    {
        return Err(unsupported(
            "curved cap and roof don't share the same directed twin",
        ));
    }
    // Load the actual complete surface restriction, not a sampled fit.
    use crate::brep::{surface_u_curve, surface_v_curve};
    let mut eave = if u {
        surface_v_curve(&roof, if low { nu - 1 } else { 0 })
    } else {
        surface_u_curve(&roof, if low { nv - 1 } else { 0 })
    };
    let [start, end_vertex] = vertices(&body, &rail)?.map(|v| v.position);
    if [eave.start_point(), eave.end_point()] == [end_vertex, start] {
        eave = eave.reverse();
    }
    if [eave.start_point(), eave.end_point()] != [start, end_vertex] || eave.domain() != (0., 1.) {
        return Err(unsupported("roof iso is not its actual full directed rail"));
    }
    let mut planar = vec![];
    for c in &eave.control_points {
        let uv =
            uv_of(chart, c.pos).ok_or_else(|| unsupported("nonexact true curved cap chart"))?;
        if lift(chart, uv)? != c.pos {
            return Err(unsupported("curved eave does not live on its actual wall"));
        }
        planar.push(WeightedUv {
            position: uv,
            weight: c.weight,
        });
    }
    let pc = curve_pcurve(
        PCurve2D::NurbsCurve {
            degree: eave.degree,
            knots: eave.knots.clone(),
            control_points: planar,
            domain: UNIT,
        },
        cap_use.orientation,
    )?;
    body.faces
        .iter_mut()
        .find(|f| f.id == roof_id)
        .unwrap()
        .surface = Surface3D::NurbsSurface { surface: roof };
    body.edges
        .iter_mut()
        .find(|e| e.id == rail.id)
        .unwrap()
        .curve = Curve3D::NurbsCurve { curve: eave };
    body.coedges
        .iter_mut()
        .find(|c| c.id == cap_use.id)
        .unwrap()
        .pcurve = pc;
    Ok(body)
}
