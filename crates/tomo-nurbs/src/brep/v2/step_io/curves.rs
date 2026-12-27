use super::*;

pub(super) fn knot_lists(ks: &[f64]) -> (String, String) {
    let mut vals = vec![];
    let mut counts = Vec::<usize>::new();
    for &v in ks {
        if vals.last() == Some(&v) {
            if let Some(n) = counts.last_mut() {
                *n += 1
            }
        } else {
            vals.push(v);
            counts.push(1)
        }
    }
    (
        counts
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(","),
        vals.into_iter().map(real).collect::<Vec<_>>().join(","),
    )
}
pub(super) fn expand_knots(m: &Val, k: &Val, expect: usize) -> R<Vec<f64>> {
    let a = m.list()?;
    let b = k.list()?;
    check(a.len() == b.len() && !a.is_empty(), "knot count mismatch")?;
    let mut out = Vec::new();
    for (i, val) in a.iter().zip(b) {
        let n = i
            .atom()?
            .parse::<usize>()
            .map_err(|_| err("invalid knot multiplicity"))?;
        let v = val.real()?;
        check(
            n > 0 && n <= expect - out.len() && out.last().is_none_or(|t| *t < v),
            "invalid knot count or order",
        )?;
        out.extend(std::iter::repeat_n(v, n))
    }
    check(out.len() == expect, "wrong expanded knot length")?;
    Ok(out)
}
pub(super) fn spline_curve(d: &Data, id: u64, scale: f64, uv: bool) -> R<crate::NurbsCurve> {
    spline_curve_xyz(d, id, scale, uv, |p| {
        Ok(d.triple(p, "CARTESIAN_POINT")? * scale)
    })
}
pub(super) fn spline_curve_xyz(
    d: &Data,
    id: u64,
    scale: f64,
    uv: bool,
    xyz: impl Fn(u64) -> R<Vec3>,
) -> R<crate::NurbsCurve> {
    spline_curve_xyz_mode(d, id, scale, uv, false, xyz)
}

pub(super) fn spline_curve_xyz_mode(
    d: &Data,
    id: u64,
    scale: f64,
    uv: bool,
    allow_closed: bool,
    xyz: impl Fn(u64) -> R<Vec3>,
) -> R<crate::NurbsCurve> {
    let item = d.get(id)?;
    let (base, knots, weights) = if item.is("B_SPLINE_CURVE_WITH_KNOTS") {
        let a = item.args("B_SPLINE_CURVE_WITH_KNOTS", 9)?;
        (&a[1..6], &a[6..], None)
    } else {
        let p = item.list()?;
        check(p.len() == 7, "unsupported complex curve")?;
        parts(p, "BOUNDED_CURVE", 0)?;
        parts(p, "CURVE", 0)?;
        parts(p, "GEOMETRIC_REPRESENTATION_ITEM", 0)?;
        parts(p, "REPRESENTATION_ITEM", 1)?[0].string()?;
        (
            parts(p, "B_SPLINE_CURVE", 5)?,
            parts(p, "B_SPLINE_CURVE_WITH_KNOTS", 3)?,
            Some(parts(p, "RATIONAL_B_SPLINE_CURVE", 1)?[0].list()?),
        )
    };
    let deg = base[0]
        .atom()?
        .parse::<usize>()
        .map_err(|_| err("bad curve degree"))?;
    let points = base[1].list()?;
    check(
        deg > 0
            && deg < points.len()
            && (base[3].atom()? == ".F." || (allow_closed && base[3].atom()? == ".T."))
            && matches!(base[4].atom()?, ".F." | ".U."),
        "requires open B-Spline curve",
    )?;
    let ks = expand_knots(&knots[0], &knots[1], points.len() + deg + 1)?;
    if let Some(w) = weights {
        check(w.len() == points.len(), "weight count mismatch")?
    }
    let cp = points
        .iter()
        .enumerate()
        .map(|(i, x)| {
            Ok(crate::ControlPoint::new(
                if uv {
                    let r = d.args(x.id()?, "CARTESIAN_POINT", 2)?[1].list()?;
                    check(r.len() == 2, "pcurve must have 2D controls")?;
                    Vec3::new(r[0].real()? * scale, r[1].real()? * scale, 0.)
                } else {
                    xyz(x.id()?)?
                },
                weights.map(|w| w[i].real()).transpose()?.unwrap_or(1.),
            ))
        })
        .collect::<R<Vec<_>>>()?;
    Ok(crate::NurbsCurve::new(
        deg,
        ks,
        cp,
        base[3].atom()? == ".T.",
    )?)
}
pub(super) fn write_curve(w: &mut Writer, c: &crate::NurbsCurve, uv: bool) -> R<u64> {
    write_curve_mode(w, c, uv, false)
}

pub(super) fn write_curve_mode(
    w: &mut Writer,
    c: &crate::NurbsCurve,
    uv: bool,
    allow_closed: bool,
) -> R<u64> {
    c.validate()?;
    check(
        allow_closed || !c.closed,
        "closed spline trim requires explicit seam",
    )?;
    let pts = c
        .control_points
        .iter()
        .map(|p| {
            if uv {
                Ok(w.put(format!(
                    "CARTESIAN_POINT('',({},{}))",
                    real(p.pos.x),
                    real(p.pos.y)
                )))
            } else {
                w.triple("CARTESIAN_POINT", p.pos)
            }
        })
        .collect::<R<Vec<_>>>()?;
    let (m, k) = knot_lists(&c.knots);
    let base = format!(
        "{},({}),.UNSPECIFIED.,{},.U.",
        c.degree,
        refs(&pts),
        if c.closed { ".T." } else { ".F." }
    );
    let knots = format!("({m}),({k}),.UNSPECIFIED.");
    Ok(if c.control_points.iter().all(|x| x.weight == 1.) {
        w.put(format!("B_SPLINE_CURVE_WITH_KNOTS('',{base},{knots})"))
    } else {
        let weights = c
            .control_points
            .iter()
            .map(|x| real(x.weight))
            .collect::<Vec<_>>()
            .join(",");
        w.put(format!("(BOUNDED_CURVE()B_SPLINE_CURVE({base})B_SPLINE_CURVE_WITH_KNOTS({knots})CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({weights}))REPRESENTATION_ITEM(''))"))
    })
}
