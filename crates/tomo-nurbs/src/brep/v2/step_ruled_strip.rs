use super::*;

pub(super) fn read_supports(d: &Data, open: bool, faces: &[u64], scale: f64) -> R<BTreeSet<u64>> {
    let mut ids = BTreeSet::new();
    let mut rational = false;
    if !open || faces.len() != 2 {
        return Ok(ids);
    }
    for f in faces {
        let id = d.args(*f, "ADVANCED_FACE", 4)?[2].id()?;
        let val = d.get(id)?;
        if !(val.is("B_SPLINE_SURFACE_WITH_KNOTS") || matches!(val, Val::List(_))) {
            return Ok(BTreeSet::new());
        }
        let net = natural_surface(d, id, scale)?;
        if (net.degree_u, net.num_u, net.degree_v, net.num_v) != (2, 3, 1, 2) {
            return Ok(BTreeSet::new());
        }
        rational |= net.control_points.iter().any(|p| p.weight != 1.);
        ids.insert(id);
    }
    if !rational {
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
        let pc = w.put(format!("PCURVE('',#{sid},#{def})"));
        edges.entry(&edge.id).or_default().push(pc);
    }
    check(
        edges.len() == 1 && edges.values().all(|pcs| pcs.len() == 2),
        "expected exactly two independently owned ruled ridge PCURVEs",
    )
}

#[cfg(test)]
#[path = "step_ruled_strip_tests.rs"]
mod tests;
