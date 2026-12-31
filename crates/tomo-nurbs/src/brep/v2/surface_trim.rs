//! Straight parameter-space trims on tensor patches. Topology is authored
//! from the surface and its analytic traces, independently of display LOD.
use super::*;
use crate::NurbsSurface;
type P = [f64; 2];
type R<T> = Result<T, BrepV2Error>;
fn invalid() -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "surface trim",
        reason: "Expected a simple polygonal trim on a regular NURBS height field.".into(),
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
use super::sweep_extrude::{validate_profile_rings, PlanarProfile, ProfileSegment};
use crate::planar_display_trim::{bridge_hole, ear_clip_impl, max_u, merge_hole, uv_signed_area};
type Region = Vec<Vec<P>>;
pub(super) fn validate_region(rings: &[Vec<P>]) -> R<()> {
    let Some((outer, holes)) = rings.split_first() else {
        return Err(invalid());
    };
    if rings
        .iter()
        .enumerate()
        .any(|(i, r)| r.len() < 3 || (uv_signed_area(r) > 0.) != (i == 0))
    {
        return Err(invalid());
    }
    let lines = |r: &Vec<P>| {
        sides(r)
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .collect()
    };
    validate_profile_rings(
        &PlanarProfile {
            frame: tomo_geom::Plane::xy(),
            outer: lines(outer),
            holes: holes.iter().map(lines).collect(),
        },
        1e-12,
    )
}
fn contains(r: &[P], p: P) -> bool {
    sides(r)
        .filter(|&(x, y)| {
            (x[1] > p[1]) != (y[1] > p[1]) && (cross(sub(y, x), sub(p, x)) > 0.) == (y[1] > x[1])
        })
        .count()
        % 2
        == 1
}
fn on_edge(p: P, x: P, y: P) -> bool {
    let d = sub(y, x);
    cross(d, sub(p, x)).abs() <= 1e-12 * d[0].hypot(d[1])
        && (0..2).all(|i| p[i] >= x[i].min(y[i]) - 1e-12 && p[i] <= x[i].max(y[i]) + 1e-12)
}
/// Each cut endpoint has one outgoing boundary path. At the next endpoint
/// cross the cut and take its mate's path. Closed walks are the new rims.
pub(super) fn partition(mut rings: Region, spans: &[(P, P)]) -> R<Vec<Region>> {
    if let ([r], [(p, q)]) = (rings.as_slice(), spans) {
        if convex(r) || convex(&r.iter().copied().rev().collect::<Vec<_>>()) {
            return Ok(pieces(r, *p, *q)?.into_iter().map(|r| vec![r]).collect());
        }
    }
    for (i, r) in rings.iter_mut().enumerate() {
        if (uv_signed_area(r) > 0.) != (i == 0) {
            r.reverse()
        }
    }
    validate_region(&rings)?;
    let ends: Vec<P> = spans.iter().flat_map(|&(p, q)| [p, q]).collect();
    let mut paths = vec![None; ends.len()];
    let mut holes = vec![];
    for (i, r) in rings.into_iter().enumerate() {
        let mut chain = vec![];
        let mut nodes = vec![];
        for (x, y) in sides(&r) {
            chain.push(x);
            for (k, &p) in ends.iter().enumerate() {
                if near(p, y) || !on_edge(p, x, y) {
                    continue;
                }
                if !near(p, x) {
                    chain.push(p)
                }
                nodes.push((chain.len() - 1, k));
            }
        }
        if nodes.is_empty() {
            if i == 0 {
                return Err(invalid());
            }
            holes.push(r);
            continue;
        }
        for j in 0..nodes.len() {
            let (a, k) = nodes[j];
            let (b, next) = nodes[(j + 1) % nodes.len()];
            let n = if b > a { b - a } else { chain.len() + b - a };
            let path = chain
                .iter()
                .cycle()
                .skip(a)
                .take(n + 1)
                .copied()
                .collect::<Vec<_>>();
            if paths[k].replace((path, next ^ 1)).is_some() {
                return Err(invalid());
            }
        }
    }
    if paths.iter().any(Option::is_none) {
        return Err(invalid());
    }
    let mut parts = vec![];
    for start in 0..paths.len() {
        if paths[start].is_none() {
            continue;
        }
        let mut ring = vec![];
        let mut k = start;
        loop {
            let (path, next) = paths[k].take().ok_or_else(invalid)?;
            ring.extend(path);
            k = next;
            if k == start {
                break;
            }
        }
        parts.push(vec![ring])
    }
    if parts.len() < 2 {
        return Err(invalid());
    }
    for hole in holes {
        let part = parts
            .iter_mut()
            .find(|p| contains(&p[0], hole[0]))
            .ok_or_else(invalid)?;
        part.push(hole)
    }
    for part in &parts {
        validate_region(part)?
    }
    Ok(parts)
}
/// Triangles are used only to clip display cells. Geometry stays in UV.
pub(super) fn display_regions(mut rings: Region) -> R<Region> {
    if rings.len() == 1 && convex(&rings[0]) {
        return Ok(rings);
    }
    let mut outer = rings.remove(0);
    rings.sort_by(|a, b| max_u(b).total_cmp(&max_u(a)));
    for hole in rings {
        let (i, j) = bridge_hole(&outer, &hole).ok_or_else(invalid)?;
        merge_hole(&mut outer, &hole, i, j);
    }
    let triangles = ear_clip_impl(&outer, true);
    if triangles.len() + 2 != outer.len() {
        return Err(invalid());
    }
    Ok(triangles
        .into_iter()
        .map(|t| t.map(|i| outer[i]).to_vec())
        .collect())
}
pub fn sheet(
    id: BodyId,
    placement: RigidPlacement,
    s: &NurbsSurface,
    rings: &[Vec<P>],
    face: &Face,
) -> R<BrepBodyV2> {
    validate_region(rings)?;
    let mut b = primitives::Builder::new(id, placement)?;
    for (index, r) in rings.iter().enumerate() {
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
        if index > 0 {
            b.sheet_hole(edges);
            continue;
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
    }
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
        && f.outer_loop.is_some()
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
// Certify the actual rational tensor net as a complete revolution of a
// positive-radius, strictly axially monotone polyline. This gives an
// injective regular chart on any proper angular interval. Reconstruct the
// source analytically from the control net, not from sampled pane geometry.
fn monotone_revolution(s: &NurbsSurface, rings: &[Vec<P>], t: f64) -> bool {
    if s.degree_u != 1 || s.degree_v != 2 || s.num_u < 2 || s.num_v != 9 {
        return false;
    }
    let (vmin, vmax) = rings.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY),
        |(a,b),p| (a.min(p[1]), b.max(p[1])));
    if vmax-vmin >= s.domain_v().1-s.domain_v().0 { return false; }
    let rows = s.control_points.chunks_exact(9).collect::<Vec<_>>();
    let center = |row: &[crate::ControlPoint]| (row[0].pos + row[4].pos)*0.5;
    let origin = center(rows[0]);
    let axial = center(rows[rows.len()-1])-origin;
    if axial.length() <= t { return false; }
    let axis = axial.normalize();
    let first = rows[0][0].pos-origin;
    if first.length() <= t { return false; }
    let ray = first.normalize();
    let mut previous = -f64::INFINITY;
    for row in &rows {
        let c = center(row);
        let station = (c-origin).dot(axis);
        let radial = row[0].pos-c;
        let radius = radial.dot(ray);
        if station <= previous+t || radius <= t
            || (c-origin-axis*station).length() > t
            || (radial-ray*radius).length() > t || radial.dot(axis).abs() > t {
            return false;
        }
        previous = station;
    }
    let Ok(profile) = crate::NurbsCurve::new(1, s.knots_u.clone(),
        rows.iter().map(|r| r[0].clone()).collect(), false) else { return false; };
    [360.,-360.].iter().any(|angle| {
        let expected = NurbsSurface::revolve(&profile, origin, axis, *angle);
        expected.knots_v == s.knots_v && expected.control_points.len() == s.control_points.len()
            && expected.control_points.iter().zip(&s.control_points).all(|(a,b)|
                a.pos.distance(b.pos) <= t && (a.weight-b.weight).abs() <= 1e-12*a.weight.abs())
    })
}

/// Exact polygonal UV sheet with true rational lifted edge curves. The
/// native validator decides if this surface chart is in a supported class.
pub fn polygonal_trimmed_sheet(id: BodyId, surface: &NurbsSurface, mut polygon: Vec<P>,
    reversed: bool, t: f64) -> R<BrepBodyV2> {
    if uv_signed_area(&polygon) < 0.0 { polygon.reverse(); }
    let range = |(min,max)| ParameterRange { min,max };
    let face = Face { id: FaceId(format!("{}:face0",id.0)),
        surface: Surface3D::NurbsSurface { surface:surface.clone() },
        domain: SurfaceDomain { u:range(surface.domain_u()),v:range(surface.domain_v()) },
        orientation: if reversed { Orientation::Reversed } else { Orientation::Forward },
        outer_loop:None, inner_loops:vec![] };
    let body = sheet(id, RigidPlacement::try_from(tomo_geom::Plane::xy())?,surface,&[polygon],&face)?;
    validate::validate(&body,t)?;
    Ok(body)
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
    if rings.iter().flatten().any(|p| {
        !(s.domain_u().0..=s.domain_u().1).contains(&p[0])
            || !(s.domain_v().0..=s.domain_v().1).contains(&p[1])
    }) {
        return Err(invalid());
    }
    validate_region(&rings)?;
    let p = s.evaluate(r[0][0], r[0][1]);
    if surface_trace::project_z(s, p, p, t).is_none() && !monotone_revolution(s, &rings, t) { return Err(invalid()); }
    let proof = sheet(b.id.clone(), b.placement, s, &rings, f)?;
    if proof != *b {
        return Err(invalid());
    }
    Ok(())
}
