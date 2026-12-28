//! Standard IFC4 geometric annotations for actual native finite curves.
use super::{
    read_spf::{SpfDocument, SpfValue as V},
    spf::{real, reference_list, Ref, Spf},
    Ifc4Error, R,
};
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{Curve3D, ParameterRange, RigidPlacement},
    ControlPoint, NurbsCurve,
};

fn bad() -> Ifc4Error {
    Ifc4Error::Invalid("invalid IFC geometric annotation")
}
fn unsupported() -> Ifc4Error {
    Ifc4Error::Unsupported("IFC annotation requires supported native curve geometry")
}
fn point(w: &mut Spf, p: Vec3) -> R<Ref> {
    w.entity(
        "IFCCARTESIANPOINT",
        format!("({},{},{})", real(p.x)?, real(p.y)?, real(p.z)?),
    )
}
fn axis(w: &mut Spf, frame: Plane) -> R<Ref> {
    RigidPlacement::try_from(frame).map_err(|_| bad())?;
    let origin = point(w, frame.origin)?;
    let direction = |w: &mut Spf, v: Vec3| {
        w.entity(
            "IFCDIRECTION",
            format!("({},{},{})", real(v.x)?, real(v.y)?, real(v.z)?),
        )
    };
    let normal = direction(w, frame.normal)?;
    let x = direction(w, frame.x_axis)?;
    w.entity("IFCAXIS2PLACEMENT3D", format!("{origin},{normal},{x}"))
}
fn numeric(v: &[f64]) -> R<String> {
    Ok(format!(
        "({})",
        v.iter().map(|&a| real(a)).collect::<R<Vec<_>>>()?.join(",")
    ))
}
pub(super) fn emit(w: &mut Spf, curve: &Curve3D, context: Ref) -> R<(Ref, Ref)> {
    let item = match curve {
        Curve3D::Line { start, end } => {
            let a = point(w, *start)?;
            let b = point(w, *end)?;
            w.entity("IFCPOLYLINE", reference_list(&[a, b]))?
        }
        Curve3D::NurbsCurve { curve } => {
            let pts = curve
                .control_points
                .iter()
                .map(|p| point(w, p.pos))
                .collect::<R<Vec<_>>>()?;
            let mut knots = Vec::new();
            let mut mult: Vec<usize> = Vec::new();
            for &k in &curve.knots {
                if knots.last() == Some(&k) {
                    if let Some(last) = mult.last_mut() {
                        *last += 1;
                    }
                } else {
                    knots.push(k);
                    mult.push(1);
                }
            }
            let mult = mult
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let base = format!(
                "{},{},.UNSPECIFIED.,{},.U.,({mult}),{},.UNSPECIFIED.",
                curve.degree,
                reference_list(&pts),
                if curve.closed { ".T." } else { ".F." },
                numeric(&knots)?
            );
            if curve.control_points.iter().all(|p| p.weight == 1.) {
                w.entity("IFCBSPLINECURVEWITHKNOTS", base)?
            } else {
                w.entity(
                    "IFCRATIONALBSPLINECURVEWITHKNOTS",
                    format!(
                        "{base},{}",
                        numeric(
                            &curve
                                .control_points
                                .iter()
                                .map(|p| p.weight)
                                .collect::<Vec<_>>()
                        )?
                    ),
                )?
            }
        }
        Curve3D::Circle { frame, radius } => {
            let p = axis(w, *frame)?;
            w.entity("IFCCIRCLE", format!("{p},{}", real(*radius)?))?
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => {
            let p = axis(w, *frame)?;
            w.entity(
                "IFCELLIPSE",
                format!("{p},{},{}", real(*radius_x)?, real(*radius_y)?),
            )?
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => {
            let p = axis(w, *frame)?;
            let c = w.entity("IFCCIRCLE", format!("{p},{}", real(*radius)?))?;
            w.entity(
                "IFCTRIMMEDCURVE",
                format!(
                    "{c},(IFCPARAMETERVALUE({})),(IFCPARAMETERVALUE({})),.T.,.PARAMETER.",
                    real(angles.min)?,
                    real(angles.max)?
                ),
            )?
        }
    };
    let rep = w.entity(
        "IFCSHAPEREPRESENTATION",
        format!("{context},'Annotation','Curve3D',({item})"),
    )?;
    let shape = w.entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({rep})"))?;
    Ok((shape, rep))
}
fn row<'a>(
    d: &'a SpfDocument,
    n: usize,
    kind: &str,
    arity: usize,
    c: &mut BTreeSet<usize>,
) -> R<&'a [V]> {
    let r = d.rows.get(&n).ok_or_else(bad)?;
    if r.keyword != kind || r.args.len() != arity {
        return Err(bad());
    }
    c.insert(n);
    Ok(&r.args)
}
fn rf(v: &V) -> R<usize> {
    if let V::Ref(n) = v {
        Ok(*n)
    } else {
        Err(bad())
    }
}
fn list(v: &V) -> R<&[V]> {
    if let V::List(a) = v {
        Ok(a)
    } else {
        Err(bad())
    }
}
fn one(v: &V) -> R<usize> {
    let [r] = list(v)? else {
        return Err(bad());
    };
    rf(r)
}
fn num(v: &V) -> R<f64> {
    match v {
        V::Real(x) if x.is_finite() => Ok(*x),
        V::Integer(n) if n.unsigned_abs() <= 1 << 53 => Ok(*n as f64),
        _ => Err(bad()),
    }
}
fn integer(v: &V) -> R<usize> {
    if let V::Integer(x) = v {
        usize::try_from(*x).map_err(|_| bad())
    } else {
        Err(bad())
    }
}
fn enum_is(v: &V, s: &str) -> bool {
    matches!(v,V::Enum(k)if k==s)
}
fn text_is(v: &V, s: &str) -> bool {
    matches!(v,V::String(k)if k==s)
}
fn read_point(d: &SpfDocument, v: &V, c: &mut BTreeSet<usize>) -> R<Vec3> {
    let a = row(d, rf(v)?, "IFCCARTESIANPOINT", 1, c)?;
    let [x, y, z] = list(&a[0])? else {
        return Err(bad());
    };
    Ok(Vec3::new(num(x)?, num(y)?, num(z)?))
}
fn read_axis(d: &SpfDocument, v: &V, c: &mut BTreeSet<usize>) -> R<Plane> {
    let a = row(d, rf(v)?, "IFCAXIS2PLACEMENT3D", 3, c)?;
    let direction = |v: &V, c: &mut BTreeSet<usize>| {
        let a = row(d, rf(v)?, "IFCDIRECTION", 1, c)?;
        let [x, y, z] = list(&a[0])? else {
            return Err(bad());
        };
        Ok(Vec3::new(num(x)?, num(y)?, num(z)?))
    };
    let origin = read_point(d, &a[0], c)?;
    let normal = direction(&a[1], c)?;
    let x_axis = direction(&a[2], c)?;
    let frame = Plane {
        origin,
        normal,
        x_axis,
        y_axis: normal.cross(x_axis),
    };
    RigidPlacement::try_from(frame).map_err(|_| bad())?;
    Ok(frame)
}
fn trim(v: &V) -> R<f64> {
    let [V::Typed(k, a)] = list(v)? else {
        return Err(bad());
    };
    if k != "IFCPARAMETERVALUE" {
        return Err(bad());
    }
    let [v] = a.as_slice() else {
        return Err(bad());
    };
    num(v)
}
pub(super) fn read(
    d: &SpfDocument,
    shape: usize,
    context: usize,
    used: &mut BTreeSet<usize>,
) -> R<(Curve3D, usize)> {
    let mut c = BTreeSet::new();
    let a = row(d, shape, "IFCPRODUCTDEFINITIONSHAPE", 3, &mut c)?;
    if !matches!(a[0], V::Null) || !matches!(a[1], V::Null) {
        return Err(bad());
    }
    let rep = one(&a[2])?;
    let a = row(d, rep, "IFCSHAPEREPRESENTATION", 4, &mut c)?;
    if rf(&a[0])? != context || !text_is(&a[1], "Annotation") || !text_is(&a[2], "Curve3D") {
        return Err(unsupported());
    }
    let item = one(&a[3])?;
    let kind = d.rows.get(&item).ok_or_else(bad)?.keyword.as_str();
    let curve = if kind == "IFCPOLYLINE" {
        let a = row(d, item, kind, 1, &mut c)?;
        let [p, q] = list(&a[0])? else {
            return Err(unsupported());
        };
        Curve3D::Line {
            start: read_point(d, p, &mut c)?,
            end: read_point(d, q, &mut c)?,
        }
    } else if kind == "IFCBSPLINECURVEWITHKNOTS" || kind == "IFCRATIONALBSPLINECURVEWITHKNOTS" {
        let rational = kind == "IFCRATIONALBSPLINECURVEWITHKNOTS";
        let a = row(d, item, kind, if rational { 9 } else { 8 }, &mut c)?;
        let degree = integer(&a[0])?;
        let pts = list(&a[1])?;
        let closed = if enum_is(&a[3], "T") {
            true
        } else if enum_is(&a[3], "F") {
            false
        } else {
            return Err(bad());
        };
        let mult = list(&a[5])?;
        let unique = list(&a[6])?;
        if mult.len() != unique.len() {
            return Err(bad());
        }
        let mut knots = Vec::new();
        for (n, k) in mult.iter().zip(unique) {
            let n = integer(n)?;
            if n == 0
                || knots.len().saturating_add(n)
                    > pts.len().saturating_add(degree).saturating_add(1)
            {
                return Err(bad());
            }
            knots.extend(std::iter::repeat_n(num(k)?, n));
        }
        let weights = if rational { Some(list(&a[8])?) } else { None };
        if weights.is_some_and(|w| w.len() != pts.len()) {
            return Err(bad());
        }
        let cp = pts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                Ok(ControlPoint::new(
                    read_point(d, p, &mut c)?,
                    weights.map(|w| num(&w[i])).transpose()?.unwrap_or(1.),
                ))
            })
            .collect::<R<Vec<_>>>()?;
        Curve3D::NurbsCurve {
            curve: NurbsCurve::new(degree, knots, cp, closed).map_err(|_| bad())?,
        }
    } else if kind == "IFCCIRCLE" {
        let a = row(d, item, kind, 2, &mut c)?;
        Curve3D::Circle {
            frame: read_axis(d, &a[0], &mut c)?,
            radius: num(&a[1])?,
        }
    } else if kind == "IFCELLIPSE" {
        let a = row(d, item, kind, 3, &mut c)?;
        Curve3D::NurbsCurve {
            curve: tomo_nurbs::nurbs_ellipse(
                read_axis(d, &a[0], &mut c)?,
                num(&a[1])?,
                num(&a[2])?,
            )
            .map_err(|_| bad())?,
        }
    } else if kind == "IFCTRIMMEDCURVE" {
        let a = row(d, item, kind, 5, &mut c)?;
        if !enum_is(&a[3], "T") || !enum_is(&a[4], "PARAMETER") {
            return Err(unsupported());
        }
        let circle = row(d, rf(&a[0])?, "IFCCIRCLE", 2, &mut c)?;
        Curve3D::Arc {
            frame: read_axis(d, &circle[0], &mut c)?,
            radius: num(&circle[1])?,
            angles: ParameterRange {
                min: trim(&a[1])?,
                max: trim(&a[2])?,
            },
        }
    } else {
        return Err(unsupported());
    };
    if c.iter().any(|n| used.contains(n)) {
        return Err(bad());
    }
    used.extend(c);
    Ok((curve, rep))
}
