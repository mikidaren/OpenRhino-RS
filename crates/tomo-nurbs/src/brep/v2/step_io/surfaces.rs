use super::*;

pub(super) fn natural_trim(s: &crate::NurbsSurface, e: &Edge, o: Orientation) -> R<PCurve2D> {
    let (u, v) = (s.domain_u(), s.domain_v());
    let uv = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
    let (a, b) = match &e.curve {
        Curve3D::Line { start, end } => (*start, *end),
        Curve3D::NurbsCurve { curve } => (curve.start_point(), curve.end_point()),
        _ => return Err(err("unsupported natural trim")),
    };
    let corners = [
        s.control_points[0].pos,
        s.control_points[(s.num_u - 1) * s.num_v].pos,
        s.control_points[s.num_u * s.num_v - 1].pos,
        s.control_points[s.num_v - 1].pos,
    ];
    let match_corner = |point: Vec3| -> R<usize> {
        let mut matches = corners
            .iter()
            .enumerate()
            .filter(|(_, c)| c.distance(point) <= 1e-9);
        let i = matches
            .next()
            .ok_or_else(|| err("non-natural NURBS trim endpoint"))?
            .0;
        check(matches.next().is_none(), "ambiguous NURBS trim endpoints")?;
        Ok(i)
    };
    let (i, j) = (match_corner(a)?, match_corner(b)?);
    check(
        (i + 1) % 4 == j || (j + 1) % 4 == i,
        "edge crosses rather than bounds patch",
    )?;
    // This proposes the parameter-side only. Before returning a body the shared
    // validator compares bases, knots, controls and weights across its full length.
    Ok(if o == Orientation::Forward {
        linear(uv[i], uv[j])
    } else {
        linear(uv[j], uv[i])
    })
}

pub(super) fn natural_surface(data: &Data, id: u64, scale: f64) -> R<crate::NurbsSurface> {
    natural_surface_xyz(data, id, |p| Ok(data.triple(p, "CARTESIAN_POINT")? * scale))
}
pub(super) fn natural_surface_xyz(
    data: &Data,
    id: u64,
    xyz: impl Fn(u64) -> R<Vec3>,
) -> R<crate::NurbsSurface> {
    let value = data.get(id)?;
    let (base, knots, weight) = if value.is("B_SPLINE_SURFACE_WITH_KNOTS") {
        let a = value.args("B_SPLINE_SURFACE_WITH_KNOTS", 13)?;
        (&a[1..8], &a[8..13], None)
    } else {
        let parts = value.list()?;
        let part = |k: &str, n: usize| -> R<&[Val]> {
            let mut it = parts.iter().filter(|v| v.is(k));
            let v = it.next().ok_or_else(|| err(format!("missing {k}")))?;
            check(it.next().is_none(), "repeated complex constituent")?;
            v.args(k, n)
        };
        check(parts.len() == 7, "unknown complex surface subtype")?;
        part("BOUNDED_SURFACE", 0)?;
        part("SURFACE", 0)?;
        part("GEOMETRIC_REPRESENTATION_ITEM", 0)?;
        part("REPRESENTATION_ITEM", 1)?[0].string()?;
        (
            part("B_SPLINE_SURFACE", 7)?,
            part("B_SPLINE_SURFACE_WITH_KNOTS", 5)?,
            Some(&part("RATIONAL_B_SPLINE_SURFACE", 1)?[0]),
        )
    };
    let count =
        |v: &Val| -> R<usize> { v.atom()?.parse().map_err(|_| err("invalid spline count")) };
    let du = count(&base[0])?;
    let dv = count(&base[1])?;
    let rows = base[2].list()?;
    check(!rows.is_empty(), "empty surface control grid")?;
    let nu = rows.len();
    let nv = rows[0].list()?.len();
    check(
        du > 0 && dv > 0 && du < nu && dv < nv,
        "invalid spline degree",
    )?;
    let ku = expand_knots(&knots[0], &knots[2], nu + du + 1)?;
    let kv = expand_knots(&knots[1], &knots[3], nv + dv + 1)?;
    check(
        matches!(base[4].atom()?, ".F." | ".U.")
            && matches!(base[5].atom()?, ".F." | ".U.")
            && matches!(base[6].atom()?, ".F." | ".U."),
        "closed/self-intersecting NURBS outside natural patch profile",
    )?;
    let weights = weight.map(Val::list).transpose()?;
    if let Some(w) = weights {
        check(w.len() == nu, "invalid rational surface row count")?;
    }
    let mut cp = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let pts = row.list()?;
        check(pts.len() == nv, "ragged spline net")?;
        let ws = weights.map(|w| w[i].list()).transpose()?;
        if let Some(w) = ws {
            check(w.len() == nv, "ragged weights")?
        }
        for (j, pt) in pts.iter().enumerate() {
            let p = xyz(pt.id()?)?;
            let w = ws.map(|t| t[j].real()).transpose()?.unwrap_or(1.);
            cp.push(crate::ControlPoint::new(p, w));
        }
    }
    Ok(crate::NurbsSurface::new(du, dv, ku, kv, nu, nv, cp)?)
}

pub(super) fn spline_entity(w: &mut Writer, s: &crate::NurbsSurface) -> R<u64> {
    // The public Rust fields can be assembled without invoking the constructor.
    // Validate their shape without trusting caller-provided grid arithmetic.
    check(
        s.num_u.checked_mul(s.num_v) == Some(s.control_points.len())
            && s.degree_u > 0
            && s.degree_u < s.num_u
            && s.degree_v > 0
            && s.degree_v < s.num_v,
        "invalid B-spline control grid dimensions or degrees",
    )?;
    let s = crate::NurbsSurface::new(
        s.degree_u,
        s.degree_v,
        s.knots_u.clone(),
        s.knots_v.clone(),
        s.num_u,
        s.num_v,
        s.control_points.clone(),
    )?;
    let rows = s
        .control_points
        .chunks(s.num_v)
        .map(|r| -> R<String> {
            let ids = r
                .iter()
                .map(|c| w.triple("CARTESIAN_POINT", c.pos))
                .collect::<R<Vec<_>>>()?;
            Ok(format!("({})", refs(&ids)))
        })
        .collect::<R<Vec<_>>>()?
        .join(",");
    let (um, uk) = knot_lists(&s.knots_u);
    let (vm, vk) = knot_lists(&s.knots_v);
    let base = format!(
        "{},{},({rows}),.UNSPECIFIED.,.F.,.F.,.U.",
        s.degree_u, s.degree_v
    );
    let knots = format!("({um}),({vm}),({uk}),({vk}),.UNSPECIFIED.");
    Ok(if s.control_points.iter().all(|p| p.weight == 1.) {
        w.put(format!("B_SPLINE_SURFACE_WITH_KNOTS('',{base},{knots})"))
    } else {
        let weights = s
            .control_points
            .chunks(s.num_v)
            .map(|r| {
                format!(
                    "({})",
                    r.iter()
                        .map(|c| real(c.weight))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        w.put(format!("(BOUNDED_SURFACE()B_SPLINE_SURFACE({base})B_SPLINE_SURFACE_WITH_KNOTS({knots})GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({weights}))REPRESENTATION_ITEM('')SURFACE())"))
    })
}

