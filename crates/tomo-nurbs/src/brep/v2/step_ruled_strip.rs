use super::*;

// Dispatch only. This never certifies a shell or changes a chart: the STEP
// reader still has to bind the actual edge uses to these support identities,
// and the native validator must prove the closed ridge and its walls.
pub(super) fn read_supports(d: &Data, open: bool, faces: &[u64], scale: f64) -> R<BTreeSet<u64>> {
    let mut ids = BTreeSet::new();
    let mut rational = false;
    let mut planes = 0;
    let expected_planes = match (open, faces.len()) {
        (true, 2) => 0,
        (false, 7) => 5,
        _ => return Ok(ids),
    };
    for f in faces {
        let face = d.args(*f, "ADVANCED_FACE", 4)?;
        if !open && face[1].refs()?.len() != 1 {
            return Ok(BTreeSet::new());
        }
        let id = face[2].id()?;
        let val = d.get(id)?;
        if !open && val.is("PLANE") {
            planes += 1;
            continue;
        }
        if !(val.is("B_SPLINE_SURFACE_WITH_KNOTS") || matches!(val, Val::List(_))) {
            return Ok(BTreeSet::new());
        }
        let net = natural_surface(d, id, scale)?;
        if (net.degree_u, net.num_u, net.degree_v, net.num_v) != (2, 3, 1, 2) {
            return Ok(BTreeSet::new());
        }
        if !open && (net.knots_u != [0., 0., 0., 1., 1., 1.] || net.knots_v != [0., 0., 1., 1.]) {
            return Ok(BTreeSet::new());
        }
        rational |= net.control_points.iter().any(|p| p.weight != 1.);
        ids.insert(id);
    }
    // Preserve the existing open rational strip scope. A closed roof
    // candidate may carry either polynomial or rational ridge controls.
    if planes != expected_planes || (open && !rational) {
        return Ok(BTreeSet::new());
    }
    check(
        ids.len() == 2,
        "ruled strip supports must have independent identities",
    )?;
    Ok(ids)
}

pub(super) fn read_iso(d: &Data, id: u64) -> R<StepTrim2d> {
    // UV is dimensionless and the tiny polynomial trace uses the same
    // absolute knot interval as the rational 3D master, not length units.
    // Never round rational chart weights to the polynomial identity
    // parameterization. Only the simple polynomial STEP entity is admitted.
    check(
        d.get(id)?.is("B_SPLINE_CURVE_WITH_KNOTS"),
        "ruled ridge pcurve requires a polynomial absolute-parameter trace",
    )?;
    let c = spline_curve(d, id, 1., true)?;
    let [a, b] = c.control_points.as_slice() else {
        return Err(err("ruled ridge pcurve must have two controls"));
    };
    let (u, v) = (a.pos.x, b.pos.x);
    check(
        c.degree == 1
            && a.weight == 1.
            && b.weight == 1.
            && u < v
            && a.pos.y == b.pos.y
            && [0., 1.].contains(&a.pos.y)
            && c.knots == [u, u, v, v],
        "ruled ridge pcurve must be an affine full-master UV chart",
    )?;
    Ok(StepTrim2d::RuledIso {
        start: [u, a.pos.y],
        end: [v, b.pos.y],
        domain: ParameterRange { min: u, max: v },
    })
}

pub(super) fn write_seam<'a>(
    w: &mut Writer,
    b: &'a BrepBodyV2,
    faces: &mut HashMap<&'a FaceId, u64>,
    edges: &mut HashMap<&'a EdgeId, Vec<u64>>,
) -> R<()> {
    super::super::validate::validate(b, 1e-9)?;
    let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('ridge UV','2D'))");
    for f in &b.faces {
        let Surface3D::NurbsSurface { surface } = &f.surface else {
            return Err(err("missing ruled panel"));
        };
        let sid = spline_entity(w, surface)?;
        faces.insert(&f.id, sid);
        let ring = b
            .loops
            .iter()
            .find(|l| f.outer_loop.as_ref() == Some(&l.id))
            .ok_or_else(|| err("missing ruled panel loop"))?;
        let mut shared = ring
            .coedges
            .iter()
            .filter_map(|c| b.coedges.iter().find(|x| x.id == *c && x.twin.is_some()));
        let co = shared.next().ok_or_else(|| err("no shared ruled master"))?;
        check(shared.next().is_none(), "ambiguous shared ruled master")?;
        let edge = b
            .edges
            .iter()
            .find(|e| e.id == co.edge)
            .ok_or_else(|| err("missing shared ruled master"))?;
        let pc = write_iso_pcurve(w, ctx, sid, co, edge)?;
        edges.entry(&edge.id).or_default().push(pc);
    }
    check(
        edges.len() == 1 && edges.values().all(|pcs| pcs.len() == 2),
        "expected exactly two independently owned ruled ridge PCURVEs",
    )
}

fn write_iso_pcurve(w: &mut Writer, ctx: u64, sid: u64, co: &Coedge, edge: &Edge) -> R<u64> {
    let PCurve2D::Line { start, end, .. } = co.pcurve else {
        return Err(err("expected linear ruled ridge chart"));
    };
    let (a, z) = if co.orientation == Orientation::Forward {
        (start, end)
    } else {
        (end, start)
    };
    let uv = crate::NurbsCurve::new(
        1,
        vec![
            edge.domain.min,
            edge.domain.min,
            edge.domain.max,
            edge.domain.max,
        ],
        [a, z]
            .map(|p| crate::ControlPoint::unweighted(Vec3::new(p[0], p[1], 0.)))
            .to_vec(),
        false,
    )?;
    let item = write_curve(w, &uv, true)?;
    let def = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{item}),#{ctx})"));
    Ok(w.put(format!("PCURVE('',#{sid},#{def})")))
}

/// Serialize only the seam proved by the native closed-ridge certificate.
/// Unlike the open strip, every closed edge has twins, so twin presence
/// alone says nothing about which edge joins the two roof owners.
pub(super) fn write_closed_seam<'a>(
    w: &mut Writer,
    b: &'a BrepBodyV2,
    proof: super::super::validate::ClosedRidgeProof,
    faces: &mut HashMap<&'a FaceId, u64>,
    edges: &mut HashMap<&'a EdgeId, Vec<u64>>,
) -> R<()> {
    let ridge = &b.edges[proof.ridge_edge];
    check(
        matches!(ridge.curve, Curve3D::NurbsCurve { .. }) && !edges.contains_key(&ridge.id),
        "missing or repeated certified closed ridge master",
    )?;
    let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('ridge UV','2D'))");
    let mut actual = Vec::with_capacity(2);
    let mut charts = Vec::with_capacity(2);
    for fi in [proof.south_face, proof.north_face] {
        let f = &b.faces[fi];
        let Surface3D::NurbsSurface { surface } = &f.surface else {
            return Err(err("closed ridge owner is not a spline panel"));
        };
        let ring = b
            .loops
            .iter()
            .find(|l| f.outer_loop.as_ref() == Some(&l.id))
            .ok_or_else(|| err("missing certified closed ridge panel loop"))?;
        let mut uses = ring
            .coedges
            .iter()
            .filter_map(|id| b.coedges.iter().find(|c| &c.id == id && c.edge == ridge.id));
        let co = uses
            .next()
            .ok_or_else(|| err("roof does not own the certified ridge"))?;
        check(
            uses.next().is_none()
                && trim(&f.surface, ridge, co.orientation, f.orientation)? == co.pcurve,
            "closed ridge chart cannot be represented losslessly",
        )?;
        let sid = spline_entity(w, surface)?;
        check(
            faces.insert(&f.id, sid).is_none(),
            "repeated closed ridge owner",
        )?;
        actual.push(co);
        charts.push(write_iso_pcurve(w, ctx, sid, co, ridge)?);
    }
    let [south, north] = actual.as_slice() else {
        return Err(err("missing closed ridge panel uses"));
    };
    check(
        south.id != north.id
            && south.twin.as_ref() == Some(&north.id)
            && north.twin.as_ref() == Some(&south.id)
            && south.orientation != north.orientation,
        "closed ridge requires opposite reciprocal roof uses",
    )?;
    edges.insert(&ridge.id, charts);
    Ok(())
}

#[cfg(test)]
#[path = "step_ruled_strip_tests.rs"]
mod tests;
