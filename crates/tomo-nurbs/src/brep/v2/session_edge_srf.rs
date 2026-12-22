//! Selected source curves stay intact. The surface is a validated trimmed plane
//! or a certified ruled surface whose two straight rulings are its side trims.
//! In particular this command never builds a patch by fitting display samples.
use super::*;
use crate::brep::v2::sweep_extrude::{
    create_loft, create_planar_srf, PlanarProfile, ProfileSegment,
};
use crate::NurbsCurve;
use std::f64::consts::FRAC_PI_2;
use tomo_geom::Plane;

pub(crate) fn read_edge_boundaries<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<EntityIdV2>, D::Error> {
    struct Edges;
    impl<'de> serde::de::Visitor<'de> for Edges {
        type Value = Vec<EntityIdV2>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("two to four exact curve IDs")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut v = Vec::with_capacity(4);
            while v.len() < 4 {
                match seq.next_element::<EntityIdV2>()? {
                    Some(id) if v.contains(&id) => {
                        return Err(serde::de::Error::custom("duplicate EdgeSrf input"))
                    }
                    Some(id) => v.push(id),
                    None => break,
                }
            }
            if v.len() < 2 || v.len() == 4 && seq.next_element::<serde::de::IgnoredAny>()?.is_some()
            {
                return Err(serde::de::Error::custom(
                    "EdgeSrf requires two to four curves",
                ));
            }
            Ok(v)
        }
    }
    d.deserialize_seq(Edges)
}

fn no(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "EdgeSrf",
        reason: reason.into(),
    }
    .into()
}
#[derive(Clone, Copy)]
struct Boundary<'a> {
    c: &'a Curve3D,
    a: Vec3,
    b: Vec3,
    rev: bool,
}
fn trig(a: f64) -> [f64; 2] {
    // Symbolic cardinal endpoints, including the seam of a semicircle:
    // do not weld arbitrary near-cardinal angles to exact axes.
    for k in -8..=8_i32 {
        if a == f64::from(k) * FRAC_PI_2 {
            return [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]][k.rem_euclid(4) as usize];
        }
    }
    [a.cos(), a.sin()]
}
impl<'a> Boundary<'a> {
    fn new(c: &'a Curve3D) -> Result<Self> {
        let (a, b) = match c {
            Curve3D::Line { start, end } => (*start, *end),
            Curve3D::NurbsCurve { curve: n }
                if !n.closed
                    && n.start_point() == n.control_points[0].pos
                    && n.end_point() == n.control_points[n.control_points.len() - 1].pos
                    && n.knots[..=n.degree].iter().all(|u| *u == n.domain().0)
                    && n.knots[n.control_points.len()..]
                        .iter()
                        .all(|u| *u == n.domain().1) =>
            {
                (
                    n.control_points[0].pos,
                    n.control_points[n.control_points.len() - 1].pos,
                )
            }
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let at = |t| {
                    let [x, y] = trig(t);
                    frame.point_at(radius * x, radius * y)
                };
                (at(angles.min), at(angles.max))
            }
            _ => {
                return Err(no(
                    "requires finite open lines, arcs or open clamped NURBS boundaries",
                ))
            }
        };
        if a == b {
            return Err(no("a selected boundary has coincident endpoints"));
        }
        Ok(Self {
            c,
            a,
            b,
            rev: false,
        })
    }
    fn flip(self) -> Self {
        Self {
            a: self.b,
            b: self.a,
            rev: !self.rev,
            ..self
        }
    }
    fn spline(self) -> Result<NurbsCurve> {
        match self.c {
            Curve3D::Line { .. } => Ok(NurbsCurve::line(self.a, self.b)),
            Curve3D::NurbsCurve { curve } if self.rev => {
                let rev = curve.reverse();
                let lo = curve.domain().0;
                let hi = curve.domain().1;
                // Missing low-order terms when mirroring a knot change the
                // basis. Refuse rather than move the selected boundary.
                for (old, new) in curve.knots.iter().rev().zip(&rev.knots) {
                    use crate::brep::v2::projection::Dyadic as D;
                    let err = D::from_f64(lo)?
                        .sub(D::from_f64(*old)?)?
                        .sub(D::from_f64(*new)?.sub(D::from_f64(hi)?)?)?;
                    if err.significand != 0 {
                        return Err(no("reverse knot is not exactly representable"));
                    }
                }
                Ok(rev)
            }
            Curve3D::NurbsCurve { curve } => Ok(curve.clone()),
            _ => Err(no(
                "ruled rail must be an exact line or compatible clamped spline",
            )),
        }
    }
}
// Order by exact shared vertices. No heuristic based on distance is permitted
// for a three/four-boundary cycle. The first curve merely selects global winding.
fn cycle<'a>(edges: &[Boundary<'a>]) -> Result<Vec<Boundary<'a>>> {
    let mut chain = vec![edges[0]];
    let mut pool = edges[1..].to_vec();
    while !pool.is_empty() {
        let last = chain.last().unwrap().b;
        let mut matches = pool
            .iter()
            .enumerate()
            .filter(|(_, e)| e.a == last || e.b == last);
        let (i, e) = matches
            .next()
            .ok_or_else(|| no("disconnected or inexact boundary endpoint"))?;
        if matches.next().is_some() {
            return Err(no("branched/ambiguous boundary junction"));
        }
        let next = if e.a == last { *e } else { e.flip() };
        pool.remove(i);
        chain.push(next);
    }
    if chain.last().unwrap().b != chain[0].a {
        return Err(no("open boundary cycle"));
    }
    Ok(chain)
}
// For a planar ring, every authored line endpoint and arc center must recover
// in the *same* model frame. No dropped component or best-fit projection.
fn plane(chain: &[Boundary<'_>]) -> Result<Plane> {
    if let Some(p) = chain.iter().find_map(|e| match e.c {
        Curve3D::Arc { frame, .. } => Some(*frame),
        _ => None,
    }) {
        return Ok(p);
    }
    if chain.len() < 3 {
        return Err(no("two coincident straight boundaries have no interior"));
    }
    let pts = chain.iter().map(|e| e.a).collect::<Vec<_>>();
    for mut frame in [Plane::xy(), Plane::xz(), Plane::yz()] {
        let d = pts[0].dot(frame.normal);
        if pts.iter().all(|p| p.dot(frame.normal) == d) {
            frame.origin = frame.normal * d;
            return Ok(frame);
        }
    }
    let n = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
    if n.length() <= GEOMETRY_TOLERANCE * GEOMETRY_TOLERANCE {
        return Err(no("singular construction plane"));
    }
    Ok(Plane::from_origin_normal(pts[0], n))
}
fn planar(id: BodyId, chain: &[Boundary<'_>]) -> Result<BrepBodyV2> {
    let frame = plane(chain)?;
    let uv = |p: Vec3| -> Result<[f64; 2]> {
        let d = p - frame.origin;
        let u = d.dot(frame.x_axis);
        let v = d.dot(frame.y_axis);
        if frame.point_at(u, v) != p {
            return Err(no(
                "boundary is not representable in the certified plane chart",
            ));
        }
        Ok([u, v])
    };
    let mut outer = Vec::with_capacity(chain.len());
    for &e in chain {
        outer.push(match e.c {
            Curve3D::Line { .. } => ProfileSegment::Line {
                start: uv(e.a)?,
                end: uv(e.b)?,
            },
            Curve3D::Arc {
                frame: f,
                radius,
                angles,
            } => {
                if f.x_axis != frame.x_axis || f.y_axis != frame.y_axis || f.normal != frame.normal
                {
                    return Err(no(
                        "arc angular chart differs from the certified surface chart",
                    ));
                }
                let (start, end) = if e.rev {
                    (angles.max, angles.min)
                } else {
                    (angles.min, angles.max)
                };
                let sweep = end - start;
                if start + sweep != end {
                    return Err(no(
                        "arc sweep is not representable without changing its endpoint",
                    ));
                }
                ProfileSegment::Arc {
                    center: uv(f.origin)?,
                    radius: *radius,
                    start_angle: start,
                    sweep_angle: sweep,
                }
            }
            _ => {
                return Err(no(
                    "planar trimmed profile supports exact line/arc boundaries",
                ))
            }
        })
    }
    let body = create_planar_srf(
        id,
        &PlanarProfile {
            frame,
            outer,
            holes: vec![],
        },
        GEOMETRY_TOLERANCE,
    )?;
    // Normalizing loop winding may reverse an analytic edge. Certify the
    // emitted model supports, not just their bounds, display or area.
    let mut unused = body.edges.iter().map(|e| &e.curve).collect::<Vec<_>>();
    for src in chain {
        let i = unused
            .iter()
            .position(|c| match (src.c, *c) {
                (Curve3D::Line { start: a, end: b }, Curve3D::Line { start: p, end: q }) => {
                    (a == p && b == q) || (a == q && b == p)
                }
                (
                    Curve3D::Arc {
                        frame: f,
                        radius: r,
                        angles: a,
                    },
                    Curve3D::Arc {
                        frame: g,
                        radius: t,
                        angles: b,
                    },
                ) => {
                    r == t
                        && f.origin == g.origin
                        && f.x_axis == g.x_axis
                        && (f.y_axis == g.y_axis && f.normal == g.normal && a == b
                            || f.y_axis == -g.y_axis
                                && f.normal == -g.normal
                                && a.min == -b.max
                                && a.max == -b.min)
                }
                _ => false,
            })
            .ok_or_else(|| {
                no("normalized planar trim no longer reproduces the selected support")
            })?;
        unused.remove(i);
    }
    if !unused.is_empty() {
        return Err(no("unexpected planar trim count"));
    }
    Ok(body)
}
fn ruled(id: BodyId, a: Boundary<'_>, b: Boundary<'_>) -> Result<BrepBodyV2> {
    Ok(create_loft(
        id,
        &[a.spline()?, b.spline()?],
        GEOMETRY_TOLERANCE,
    )?)
}
fn surface(id: BodyId, edges: &[Boundary<'_>]) -> Result<BrepBodyV2> {
    if let [a, b] = edges {
        let da = [a.a == b.a || a.a == b.b, a.b == b.a || a.b == b.b];
        if da == [true, true] {
            return planar(id, &cycle(edges)?);
        }
        if da[0] || da[1] {
            let a = if da[0] { a.flip() } else { *a };
            let b = if b.a == a.b { *b } else { b.flip() };
            let closing = Curve3D::Line {
                start: b.b,
                end: a.a,
            };
            return planar(id, &[a, b, Boundary::new(&closing)?]);
        }
        // Independent rails: prefer the shorter end connector pairing. If
        // neither pairing is distinguishable at model precision do not guess.
        let direct = distance(a.a, b.a)? + distance(a.b, b.b)?;
        let reverse = distance(a.a, b.b)? + distance(a.b, b.a)?;
        if !(direct - reverse).is_finite() || (direct - reverse).abs() <= GEOMETRY_TOLERANCE {
            return Err(no("ambiguous rail orientation"));
        }
        return ruled(id, *a, if direct < reverse { *b } else { b.flip() });
    }
    let chain = cycle(edges)?;
    let planar_err = match planar(id.clone(), &chain) {
        Ok(body) => return Ok(body),
        Err(e) => e,
    };
    if chain.len() == 4 {
        for i in 0..2 {
            if matches!(chain[(i + 1) % 4].c, Curve3D::Line { .. })
                && matches!(chain[(i + 3) % 4].c, Curve3D::Line { .. })
            {
                // The exact endpoint graph above proves the connector lines
                // are precisely the constant-u rulings of this ruled patch.
                if let Ok(body) = ruled(id.clone(), chain[i], chain[(i + 2) % 4].flip()) {
                    return Ok(body);
                }
            }
        }
    }
    Err(planar_err)
}
impl KernelSessionV2 {
    pub(super) fn prepare_edge_srf(
        &self,
        id: BodyId,
        boundaries: Vec<EntityIdV2>,
    ) -> Result<Option<EntityEdit>> {
        if !(2..=4).contains(&boundaries.len())
            || boundaries.iter().collect::<BTreeSet<_>>().len() != boundaries.len()
        {
            return Err(no("select two to four distinct curve IDs"));
        }
        self.check_exact_edit_access(&boundaries)?;
        let edges = boundaries
            .iter()
            .map(|id| match self.entity(id) {
                Some(KernelEntityV2::Curve { curve, .. }) => Boundary::new(curve),
                Some(_) => Err(no("selected boundary is not a standalone exact curve")),
                None => Err(KernelSessionErrorV2::MissingEntity(id.clone())),
            })
            .collect::<Result<Vec<_>>>()?;
        self.body_insert(surface(id, &edges)?)
    }
}
#[cfg(test)]
#[path = "session_edge_srf_tests.rs"]
mod tests;
