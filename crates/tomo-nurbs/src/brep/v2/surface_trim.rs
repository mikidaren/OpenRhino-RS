//! Straight parameter-space trims on tensor patches. Topology is authored
//! from the surface and its analytic traces, independently of display LOD.
use super::*;
use crate::NurbsSurface;
type P = [f64; 2];
type R<T> = Result<T, BrepV2Error>;
fn invalid() -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "surface trim",
        reason: "Expected a simple convex trim on a regular NURBS height field.".into(),
    }
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn interp(a: P, b: P, t: f64) -> P {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn sides(r: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}
fn near(a: P, b: P) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-12
}
pub fn loops(b: &BrepBodyV2, f: &Face) -> R<Vec<Vec<P>>> {
    if f.outer_loop.is_none() {
        let (u, v) = (f.domain.u, f.domain.v);
        return Ok(vec![vec![
            [u.min, v.min],
            [u.max, v.min],
            [u.max, v.max],
            [u.min, v.max],
        ]]);
    }
    measure::trims(b, f)?
        .into_iter()
        .map(|ring| {
            ring.into_iter()
                .map(|c| match c {
                    PCurve2D::Line { start, .. } => Ok(*start),
                    _ => Err(invalid()),
                })
                .collect()
        })
        .collect()
}
pub fn clip(r: &[P], a: P, b: P) -> Vec<P> {
    let mut out = vec![];
    let d = sub(b, a);
    for (x, y) in sides(r) {
        let h = cross(d, sub(x, a));
        let k = cross(d, sub(y, a));
        if h >= 0. {
            out.push(x)
        }
        if h * k < 0. {
            out.push(interp(x, y, h / (h - k)))
        }
    }
    out.dedup_by(|x, y| near(*x, *y));
    if out.len() > 1 && near(out[0], *out.last().unwrap()) {
        out.pop();
    }
    out
}
fn convex(r: &[P]) -> bool {
    r.len() >= 3
        && sides(r).all(|(x, y)| {
            r.iter()
                .all(|p| *p == x || *p == y || cross(sub(y, x), sub(*p, x)) > 0.)
        })
}
pub fn pieces(r: &[P], p: P, q: P) -> R<[Vec<P>; 2]> {
    let mut r = r.to_vec();
    if !convex(&r) {
        r.reverse()
    }
    let boundary = |point| sides(&r).any(|(a, b)| cross(sub(b, a), sub(point, a)).abs() < 1e-10);
    if !convex(&r) || !boundary(p) || !boundary(q) {
        return Err(invalid());
    }
    let parts = [clip(&r, p, q), clip(&r, q, p)];
    if !parts.iter().all(|r| convex(r)) {
        return Err(invalid());
    }
    Ok(parts)
}
pub fn sheet(
    id: BodyId,
    placement: RigidPlacement,
    s: &NurbsSurface,
    r: &[P],
    face: &Face,
) -> R<BrepBodyV2> {
    if !convex(r) {
        return Err(invalid());
    }
    let mut b = primitives::Builder::new(id, placement)?;
    let ids: Vec<_> = r.iter().map(|p| b.vertex(s.evaluate(p[0], p[1]))).collect();
    let unit = ParameterRange { min: 0., max: 1. };
    let mut edges = Vec::new();
    for (i, (x, y)) in sides(r).enumerate() {
        let curve = surface_trace::uv_segment(s, x, y)?;
        let e = b.edge(
            ids[i],
            ids[(i + 1) % r.len()],
            Curve3D::NurbsCurve { curve },
            unit,
        );
        edges.push((
            e,
            Orientation::Forward,
            PCurve2D::Line {
                start: x,
                end: y,
                domain: unit,
            },
        ));
    }
    let range = |(min, max)| ParameterRange { min, max };
    b.face(
        Surface3D::NurbsSurface { surface: s.clone() },
        SurfaceDomain {
            u: range(s.domain_u()),
            v: range(s.domain_v()),
        },
        face.orientation,
        edges,
    );
    let mut part = b.finish_sheet();
    part.faces[0].id = face.id.clone();
    part.shells[0].faces[0] = face.id.clone();
    Ok(part)
}
pub fn candidate(b: &BrepBodyV2) -> bool {
    let [f] = b.faces.as_slice() else {
        return false;
    };
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return false;
    };
    let (u, v) = (f.domain.u, f.domain.v);
    matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Open)
        && f.inner_loops.is_empty() && f.outer_loop.is_some()
        && b.edges.len()>=3
        && b.edges.iter().all(|e|matches!(&e.curve,Curve3D::NurbsCurve{curve} if Some(curve.degree)==s.degree_u.checked_add(s.degree_v)))
        && b.coedges.iter().all(|c|matches!(c.pcurve,PCurve2D::Line{..}))
        && b.coedges.iter().any(|c|{
            let PCurve2D::Line{start:x,end:y,..}=c.pcurve else{return false};
            let on_u=x[0]==y[0]&&(x[0]==u.min||x[0]==u.max);
            let on_v=x[1]==y[1]&&(x[1]==v.min||x[1]==v.max);
            !on_u&&!on_v
        })
}
pub fn verify(b: &BrepBodyV2, t: f64) -> R<()> {
    let f = &b.faces[0];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(invalid());
    };
    NurbsSurface::new(
        s.degree_u,
        s.degree_v,
        s.knots_u.clone(),
        s.knots_v.clone(),
        s.num_u,
        s.num_v,
        s.control_points.clone(),
    )?;
    let rings = loops(b, f)?;
    let r = &rings[0];
    if !convex(r)
        || r.iter().any(|p| {
            !(s.domain_u().0..=s.domain_u().1).contains(&p[0])
                || !(s.domain_v().0..=s.domain_v().1).contains(&p[1])
        })
    {
        return Err(invalid());
    }
    let p = s.evaluate(r[0][0], r[0][1]);
    surface_trace::project_z(s, p, p, t).ok_or_else(invalid)?;
    let proof = sheet(b.id.clone(), b.placement, s, r, f)?;
    if proof != *b {
        return Err(invalid());
    }
    Ok(())
}
