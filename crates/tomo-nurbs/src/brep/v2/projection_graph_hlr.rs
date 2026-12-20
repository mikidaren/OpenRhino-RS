//! Exact orthographic line visibility under bounded polynomial tensor graphs.
//! The projection chart must be affine and invertible on the actual full
//! natural rectangle; quadratic×quadratic supports yield quartic depth
//! predicates. Bernstein sign exclusion and exact dyadic bisection certify
//! all events or refuse; no fitted roots, chord replacement or sampling.
use super::*;
use crate::brep::v2::Face;

const MAX_DEGREE: usize = 4;
const MAX_ROOT_DEPTH: usize = 48;
const MAX_ROOT_NODES: usize = 2048;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type Poly = [D; MAX_DEGREE + 1];

fn det(a: P2, b: P2) -> R<D> {
    a[0].mul(b[1])?.sub(a[1].mul(b[0])?)
}
fn diff(a: P2, b: P2) -> R<P2> {
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?])
}
fn count(n: usize) -> D {
    D::normalize(n as i128, 0)
}
fn binom(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    (0..k).fold(1, |v, i| v * (n - i) / (i + 1))
}
fn constant(n: D) -> Poly {
    [n, D::ZERO, D::ZERO, D::ZERO, D::ZERO]
}
fn affine(a: D, b: D) -> Poly {
    [a, b, D::ZERO, D::ZERO, D::ZERO]
}
fn add_poly(a: Poly, b: Poly) -> R<Poly> {
    let mut out = constant(D::ZERO);
    for i in 0..=MAX_DEGREE {
        out[i] = a[i].add(b[i])?;
    }
    Ok(out)
}
fn scale_poly(p: Poly, k: D) -> R<Poly> {
    let mut out = constant(D::ZERO);
    for i in 0..=MAX_DEGREE {
        out[i] = p[i].mul(k)?;
    }
    Ok(out)
}
fn mul_poly(a: Poly, b: Poly) -> R<Poly> {
    let mut out = constant(D::ZERO);
    for (i, v) in a.into_iter().enumerate() {
        if v == D::ZERO {
            continue;
        }
        for (j, w) in b.into_iter().enumerate() {
            if w == D::ZERO {
                continue;
            }
            if i + j > MAX_DEGREE {
                return Err(arithmetic());
            }
            out[i + j] = out[i + j].add(v.mul(w)?)?;
        }
    }
    Ok(out)
}
fn pow_poly(p: Poly, e: usize) -> R<Poly> {
    let mut q = constant(D::ONE);
    for _ in 0..e {
        q = mul_poly(q, p)?;
    }
    Ok(q)
}
fn pow_d(n: D, e: usize) -> R<D> {
    (0..e).try_fold(D::ONE, |a, _| a.mul(n))
}
fn degree(p: Poly) -> usize {
    p.iter().rposition(|&v| v != D::ZERO).unwrap_or(0)
}
/// Sign of the exact polynomial at rational master parameter t, with every
/// term scaled by the same positive denominator power.
fn poly_sign(p: Poly, t: Ratio) -> R<Ordering> {
    let n = degree(p);
    let mut val = p[n];
    let mut denom = D::ONE;
    for k in (0..n).rev() {
        denom = denom.mul(t.d)?;
        val = val.mul(t.n)?.add(p[k].mul(denom)?)?;
    }
    Ok(val.sign())
}
/// Power polynomial -> Bernstein coefficients on the exact finite master
/// interval. The transform uses a common positive homogeneous denominator;
/// multiplying by n! clears the Bernstein conversion divisors.
fn bernstein_on_interval(p: Poly, lo: Ratio, hi: Ratio) -> R<Vec<D>> {
    let n = degree(p);
    let d = lo.d.mul(hi.d)?;
    let a = lo.n.mul(hi.d)?;
    let b = hi.n.mul(lo.d)?.sub(a)?;
    let x = affine(a, b);
    let mut q = constant(D::ZERO);
    for (k, v) in p.into_iter().enumerate().take(n + 1) {
        q = add_poly(q, scale_poly(pow_poly(x, k)?, v.mul(pow_d(d, n - k)?)?)?)?;
    }
    let factorial = (1..=n).product::<usize>();
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let mut value = D::ZERO;
        for (k, v) in q.into_iter().enumerate().take(i + 1) {
            let scale = count(binom(i, k) * (factorial / binom(n, k)));
            value = value.add(v.mul(scale)?)?;
        }
        out.push(value);
    }
    Ok(out)
}
fn variations(p: &[D]) -> usize {
    let mut prior = Equal;
    let mut count = 0;
    for v in p {
        let now = v.sign();
        if now == Equal {
            continue;
        }
        count += usize::from(prior != Equal && now != prior);
        prior = now;
    }
    count
}
fn split_half(p: &[D]) -> R<(Vec<D>, Vec<D>)> {
    let mut row = p.to_vec();
    let mut left = vec![row[0]];
    let mut right = vec![*row.last().ok_or_else(arithmetic)?];
    while row.len() > 1 {
        let mut next = Vec::with_capacity(row.len() - 1);
        for w in row.windows(2) {
            next.push(w[0].add(w[1])?.mul(D(1, -1))?);
        }
        left.push(next[0]);
        right.push(*next.last().ok_or_else(arithmetic)?);
        row = next;
    }
    right.reverse();
    Ok((left, right))
}

/// Sign variation bounds the number of interior roots, counting
/// multiplicity. Zero variation proves none. Recursing only ambiguous
/// intervals eventually exposes exact representable roots as subdivision
/// endpoints or returns a typed unresolved error. Only the actual footprint
/// interval is relevant. Even roots and tangencies are isolated, so an
/// interval midpoint never masquerades as a whole positive-length cover.
fn isolate_roots(
    events: &mut Vec<Ratio>,
    coeff: &[D],
    lo: Ratio,
    hi: Ratio,
    footprint: [Ratio; 2],
    depth: usize,
    work: &mut usize,
) -> R<()> {
    *work += 1;
    if *work > MAX_ROOT_NODES {
        return Err(unresolved(
            "graph visibility root isolation work budget exceeded",
        ));
    }
    if hi.cmp(footprint[0])? != Greater || lo.cmp(footprint[1])? != Less || variations(coeff) == 0 {
        return Ok(());
    }
    if depth == MAX_ROOT_DEPTH {
        return Err(unresolved(
            "graph depth transition has no bounded exact representable master root",
        ));
    }
    let mid = lo.midpoint(hi)?;
    let (left, right) = split_half(coeff)?;
    if *left.last().ok_or_else(arithmetic)? == D::ZERO && interior(mid, footprint[0], footprint[1])?
    {
        // Explicitly require exact master representation for depth events.
        mid.exact_float()?;
        insert(events, mid)?;
    }
    isolate_roots(events, &left, lo, mid, footprint, depth + 1, work)?;
    isolate_roots(events, &right, mid, hi, footprint, depth + 1, work)
}
fn neg_f(f: F) -> R<F> {
    Ok(F {
        a: f.a.neg()?,
        b: f.b.neg()?,
        c: f.c.neg()?,
    })
}
/// Intersect the current exact master range with an affine nonnegative
/// predicate. A point contact is retained as an event, not mistaken for
/// positive-length occlusion.
fn clip_nonnegative(range: [Ratio; 2], f: F) -> R<Option<[Ratio; 2]>> {
    let [a, b] = range;
    let l = f.sign(Witness::Line(a))?;
    let r = f.sign(Witness::Line(b))?;
    match (l, r) {
        (Less, Less) => Ok(None),
        (Less, _) => Ok(Some([f.line_root()?.ok_or_else(arithmetic)?, b])),
        (_, Less) => Ok(Some([a, f.line_root()?.ok_or_else(arithmetic)?])),
        _ => Ok(Some(range)),
    }
}

pub(super) struct GraphMask {
    pub(super) bounds: [P2; 2],
    origin: P2,
    du: P2,
    dv: P2,
    denom: D,
    negate_det: bool,
    degrees: [usize; 2],
    depths: Vec<D>,
}

fn natural_knots(k: &[f64], degree: usize) -> bool {
    if k.len() != 2 * (degree + 1) {
        return false;
    }
    let a = k[0];
    let b = *k.last().unwrap();
    a.is_finite()
        && b.is_finite()
        && a < b
        && k[..=degree].iter().all(|&x| x == a)
        && k[degree + 1..].iter().all(|&x| x == b)
}
fn natural_boundary(body: &BrepBodyV2, f: &Face, s: &crate::NurbsSurface) -> R<()> {
    let outer = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported("graph mask has no outer loop"))?;
    if !f.inner_loops.is_empty() {
        return Err(unsupported(
            "graph visibility requires the full natural rectangle",
        ));
    }
    let ring = body
        .loops
        .iter()
        .find(|l| &l.id == outer)
        .ok_or_else(|| unsupported("missing graph mask loop"))?;
    if ring.coedges.len() != 4 {
        return Err(unsupported(
            "graph visibility requires four natural boundary uses",
        ));
    }
    let uv = [
        [f.domain.u.min, f.domain.v.min],
        [f.domain.u.max, f.domain.v.min],
        [f.domain.u.max, f.domain.v.max],
        [f.domain.u.min, f.domain.v.max],
    ];
    let p = s.degree_u;
    let q = s.degree_v;
    let ij = [[0, 0], [p, 0], [p, q], [0, q]];
    let cp_at = |i: usize, j: usize| s.control_points[i * s.num_v + j].pos;
    let mut sides = BTreeSet::new();
    for id in &ring.coedges {
        let c = body
            .coedges
            .iter()
            .find(|x| &x.id == id)
            .ok_or_else(|| unsupported("missing graph mask coedge"))?;
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return Err(unsupported(
                "graph visibility requires affine natural boundary trims",
            ));
        };
        if domain != UNIT {
            return Err(unsupported(
                "graph mask trim domain is not the unit line interval",
            ));
        }
        let corner = |u| {
            uv.iter()
                .position(|&x| x == u)
                .ok_or_else(|| unresolved("graph mask trim does not end at a natural corner"))
        };
        let a = corner(start)?;
        let b = corner(end)?;
        let valid = if f.orientation == Orientation::Forward {
            (a + 1) % 4 == b
        } else {
            (b + 1) % 4 == a
        };
        if !valid || !sides.insert(a) {
            return Err(unresolved(
                "graph mask boundary is not a full directed natural rectangle",
            ));
        }
        let e = body
            .edges
            .iter()
            .find(|x| x.id == c.edge)
            .ok_or_else(|| unsupported("missing graph mask edge"))?;
        let [a, b] = if c.orientation == Orientation::Forward {
            [a, b]
        } else {
            [b, a]
        };
        let (a, b) = (ij[a], ij[b]); // native master direction
        let varying_u = a[0] != b[0];
        let n = if varying_u { p } else { q };
        let row = (0..=n)
            .map(|k| {
                if varying_u {
                    cp_at(if a[0] == 0 { k } else { n - k }, a[1])
                } else {
                    cp_at(a[0], if a[1] == 0 { k } else { n - k })
                }
            })
            .collect::<Vec<_>>();
        let vertex = |v: &super::super::VertexId| {
            body.vertices
                .iter()
                .find(|x| &x.id == v)
                .map(|x| x.position)
                .ok_or_else(|| unsupported("missing graph mask vertex"))
        };
        let first = row[0];
        let last = row[n];
        if vertex(&e.start)? != first || vertex(&e.end)? != last {
            return Err(unresolved(
                "graph boundary endpoint differs from actual surface control corner",
            ));
        }
        match &e.curve {
            Curve3D::Line { start, end } => {
                if e.domain != UNIT || *start != first || *end != last {
                    return Err(unresolved(
                        "graph linear master changed its exact endpoints/domain",
                    ));
                }
                let origin = vec(first)?;
                let delta = sub3(vec(last)?, origin)?;
                for (i, &point) in row.iter().enumerate() {
                    let d = sub3(vec(point)?, origin)?;
                    for k in 0..3 {
                        if d[k].mul(count(n))? != delta[k].mul(count(i))? {
                            return Err(unresolved(
                                "graph eave is not exactly its authored line master",
                            ));
                        }
                    }
                }
            }
            Curve3D::NurbsCurve { curve } => {
                let knots = if varying_u { &s.knots_u } else { &s.knots_v };
                if curve.degree != n
                    || &curve.knots != knots
                    || curve.closed
                    || curve.control_points.len() != row.len()
                    || curve.domain() != (e.domain.min, e.domain.max)
                    || curve
                        .control_points
                        .iter()
                        .zip(&row)
                        .any(|(cp, point)| cp.weight != 1. || cp.pos != *point)
                {
                    return Err(unresolved(
                        "graph spline rail is not the complete authored natural restriction",
                    ));
                }
            }
            _ => {
                return Err(unsupported(
                    "graph mask rail is neither an exact line nor natural polynomial spline",
                ))
            }
        }
    }
    Ok(())
}
impl GraphMask {
    pub(super) fn from_face(body: &BrepBodyV2, face: &Face, view: &ProjectionFrame) -> R<Self> {
        let Surface3D::NurbsSurface { surface: s } = &face.surface else {
            return Err(unsupported(
                "graph mask requires a polynomial tensor support",
            ));
        };
        let [p, q] = [s.degree_u, s.degree_v];
        if !(1..=2).contains(&p)
            || !(1..=2).contains(&q)
            || s.num_u != p + 1
            || s.num_v != q + 1
            || s.control_points.len() != (p + 1) * (q + 1)
            || !natural_knots(&s.knots_u, p)
            || !natural_knots(&s.knots_v, q)
            || !s.control_points.iter().all(|c| c.weight == 1.)
            || s.domain_u() != (face.domain.u.min, face.domain.u.max)
            || s.domain_v() != (face.domain.v.min, face.domain.v.max)
        {
            return Err(unsupported("graph mask needs a full unit-weight polynomial natural patch of degree at most (2,2)"));
        }
        natural_boundary(body, face, s)?;
        let net = s
            .control_points
            .iter()
            .map(|c| p3(view.project_local_point(&body.placement, c.pos)?))
            .collect::<R<Vec<_>>>()?;
        let origin = xy(net[0]);
        let du = diff(xy(net[p * (q + 1)]), origin)?;
        let dv = diff(xy(net[q]), origin)?;
        let det0 = det(du, dv)?;
        if det0 == D::ZERO {
            return Err(unsupported("projected graph chart is not injective"));
        }
        let mut bounds = [origin; 2];
        let mut depths = Vec::new();
        for i in 0..=p {
            for j in 0..=q {
                let a = net[i * (q + 1) + j];
                for k in 0..2 {
                    if a[k].sub(origin[k])?.mul(count(p * q))?
                        != du[k].mul(count(i * q))?.add(dv[k].mul(count(j * p))?)?
                    {
                        return Err(unsupported(
                            "projected NURBS chart is not the exact affine Bernstein grid",
                        ));
                    }
                    if a[k].cmp(bounds[0][k])? == Less {
                        bounds[0][k] = a[k];
                    }
                    if a[k].cmp(bounds[1][k])? == Greater {
                        bounds[1][k] = a[k];
                    }
                }
                depths.push(a[2]);
            }
        }
        Ok(Self {
            bounds,
            origin,
            du,
            dv,
            denom: det0.abs()?,
            negate_det: det0.sign() == Less,
            degrees: [p, q],
            depths,
        })
    }
    fn chart(&self, c: CameraCurve) -> R<[F; 2]> {
        let p = diff(xy(c.p), self.origin)?;
        let a = xy(c.a);
        let b = xy(c.b);
        let mut u = F {
            a: det(p, self.dv)?,
            b: det(a, self.dv)?,
            c: det(b, self.dv)?,
        };
        let mut v = F {
            a: det(self.du, p)?,
            b: det(self.du, a)?,
            c: det(self.du, b)?,
        };
        if self.negate_det {
            u = neg_f(u)?;
            v = neg_f(v)?;
        }
        Ok([u, v])
    }
    fn other(&self, f: F) -> R<F> {
        Ok(F {
            a: self.denom.sub(f.a)?,
            b: f.b.neg()?,
            c: f.c.neg()?,
        })
    }
    /// Conservative exact conic classification, not a trigonometric root
    /// solver. The actual camera conic has constant depth. On each cardinal
    /// quarter the four affine footprint support functions have algebraically
    /// certified extrema; a complete nonnegative quarter is contained, a
    /// strictly outside open interval is irrelevant. The graph's complete
    /// Bernstein depth hull must then prove all rays nearer or none.
    pub(super) fn prepare_conic_quadrant(&self, c: CameraCurve, q: usize) -> R<bool> {
        if c.a[2] != D::ZERO || c.b[2] != D::ZERO {
            return Err(unsupported(
                "graph conic visibility needs a constant camera depth",
            ));
        }
        let mut min = self.depths[0];
        let mut max = min;
        for &z in &self.depths {
            if z.cmp(min)? == Less {
                min = z;
            }
            if z.cmp(max)? == Greater {
                max = z;
            }
        }
        if c.p[2].cmp(max)? != Less {
            return Ok(false);
        }
        let [u, v] = self.chart(c)?;
        let mut uncertain = false;
        for f in [u, self.other(u)?, v, self.other(v)?] {
            let (a, b, m) = f.extrema(q)?;
            let signs = [Some(a), Some(b), m];
            if signs.iter().flatten().all(|s| *s != Greater)
                && (f.a != D::ZERO || f.b != D::ZERO || f.c != D::ZERO)
            {
                // A nonzero affine trigonometric predicate cannot vanish on
                // an open interval. Boundary-only points don't hide a span.
                return Ok(false);
            }
            uncertain |= signs.iter().flatten().any(|s| *s == Less);
        }
        if uncertain {
            return Err(unresolved(
                "graph conic footprint transition is noncardinal",
            ));
        }
        if c.p[2].cmp(min)? == Less {
            return Ok(true);
        }
        Err(unresolved(
            "graph conic depth overlaps its exact control hull",
        ))
    }
    fn depth_polynomial(&self, c: CameraCurve, [u, v]: [F; 2]) -> R<Poly> {
        let [p, q] = self.degrees;
        let u0 = self.other(u)?;
        let v0 = self.other(v)?;
        let [u, u0, v, v0] = [u, u0, v, v0].map(|f| affine(f.a, f.b));
        let mut sum = constant(D::ZERO);
        for i in 0..=p {
            let up = mul_poly(pow_poly(u, i)?, pow_poly(u0, p - i)?)?;
            for j in 0..=q {
                let vp = mul_poly(pow_poly(v, j)?, pow_poly(v0, q - j)?)?;
                let k = self.depths[i * (q + 1) + j].mul(count(binom(p, i) * binom(q, j)))?;
                sum = add_poly(sum, scale_poly(mul_poly(up, vp)?, k)?)?;
            }
        }
        add_poly(
            sum,
            scale_poly(affine(c.p[2], c.a[2]), pow_d(self.denom, p + q)?.neg()?)?,
        )
    }
    pub(super) fn covering(&self, c: CameraCurve, w: Witness) -> R<bool> {
        let t = match w {
            Witness::Line(t) => t,
            Witness::Quadrant(q) => return self.prepare_conic_quadrant(c, q),
        };
        if c.b != [D::ZERO; 3] {
            return Err(unsupported(
                "graph line visibility requires an affine master",
            ));
        }
        let [u, v] = self.chart(c)?;
        for f in [u, self.other(u)?, v, self.other(v)?] {
            if f.sign(w)? == Less {
                return Ok(false);
            }
        }
        Ok(poly_sign(self.depth_polynomial(c, [u, v])?, t)? == Greater)
    }
    pub(super) fn line_events(
        &self,
        events: &mut Vec<Ratio>,
        c: CameraCurve,
        lo: Ratio,
        hi: Ratio,
    ) -> R<()> {
        if c.b != [D::ZERO; 3] {
            return Err(unsupported(
                "graph line visibility requires an affine master",
            ));
        }
        let [u, v] = self.chart(c)?;
        let mut footprint = [lo, hi];
        for f in [u, self.other(u)?, v, self.other(v)?] {
            let Some(next) = clip_nonnegative(footprint, f)? else {
                return Ok(());
            };
            footprint = next;
        }
        for t in footprint {
            if interior(t, lo, hi)? {
                insert(events, t)?;
            }
        }
        if footprint[0].cmp(footprint[1])? != Less {
            return Ok(());
        }
        let p = self.depth_polynomial(c, [u, v])?;
        let coeff = bernstein_on_interval(p, lo, hi)?;
        isolate_roots(events, &coeff, lo, hi, footprint, 0, &mut 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        projection::{project_body_edges_exact, ProjectionView},
        sweep_extrude::{
            create_heightfield_solid, create_planar_srf, PlanarProfile, ProfileSegment,
        },
    };
    use crate::{ControlPoint, NurbsSurface};
    const T: f64 = 1e-9;

    fn roof(id: &str, four_roots: bool) -> BrepBodyV2 {
        let mut cp = Vec::new();
        for i in 0..3 {
            for j in 0..3 {
                let (u, v) = (i as f64 * 0.5, j as f64 * 0.5);
                let center = i == 1 && j == 1;
                let z = if four_roots {
                    10. + 5.5 * u * (1. - v) - if center { 4. } else { 0. }
                } else {
                    2. + if center { 4. } else { 0. }
                };
                cp.push(ControlPoint::new(Vec3::new(8. * u, 4. * v, z), 1.));
            }
        }
        let surface = NurbsSurface::new(
            2,
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![0., 0., 0., 1., 1., 1.],
            3,
            3,
            cp,
        )
        .unwrap();
        create_heightfield_solid(BodyId(id.into()), Plane::xy(), 8., 4., &surface, T).unwrap()
    }
    fn sheet(id: &str, points: [[f64; 2]; 4], z: f64) -> BrepBodyV2 {
        let frame = Plane {
            origin: Vec3::new(0., 0., z),
            ..Plane::xy()
        };
        let outline = (0..4)
            .map(|i| ProfileSegment::Line {
                start: points[i],
                end: points[(i + 1) % 4],
            })
            .collect();
        create_planar_srf(
            BodyId(id.into()),
            &PlanarProfile {
                frame,
                outer: outline,
                holes: vec![],
            },
            T,
        )
        .unwrap()
    }
    fn line(view: &ProjectionFrame, x: [f64; 2], end: [f64; 2], z: f64) -> ProjectedEdge {
        let source = sheet(
            "real diagonal source",
            [x, end, [end[0], end[1] + 2.], [x[0], x[1] + 2.]],
            z,
        );
        let a = view.project_point(Vec3::new(x[0], x[1], z)).unwrap();
        let b = view.project_point(Vec3::new(end[0], end[1], z)).unwrap();
        project_body_edges_exact(&source, view, T)
            .unwrap()
            .into_iter()
            .find(|e| e.curve == ProjectedCurve::Line { start: a, end: b })
            .expect("actual source body must contain this directed line master")
    }
    fn roof_owner(body: &BrepBodyV2) -> FaceOccluder {
        let f = body
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .unwrap();
        FaceOccluder {
            body: body.id.clone(),
            face: f.id.clone(),
        }
    }
    fn sig(spans: &[VisibilitySpan]) -> Vec<(f64, f64, Visibility)> {
        spans
            .iter()
            .map(|s| (s.interval.min, s.interval.max, s.visibility))
            .collect()
    }

    #[test]
    fn graph_hlr_four_actual_quartic_roots_not_detectable_by_endpoints_and_midpoint() {
        let b = roof("four root roof", true);
        let view = ProjectionFrame::new(ProjectionView::Top).unwrap();
        // h(t)-z= -16(t-1/8)(t-3/8)(t-5/8)(t-7/8).
        // Both source endpoints and midpoint are behind no roof: only an
        // exact complete root partition sees the two positive open intervals.
        let source = line(&view, [0., 0.], [8., 4.], 10. + 105. / 256.);
        let spans = classify_projected_edges(&[source.clone()], &[b.clone()], &view, T).unwrap();
        assert_eq!(
            sig(&spans),
            [
                (0., 0.125, Visibility::Visible),
                (0.125, 0.375, Visibility::Hidden),
                (0.375, 0.625, Visibility::Visible),
                (0.625, 0.875, Visibility::Hidden),
                (0.875, 1., Visibility::Visible),
            ]
        );
        let owner = roof_owner(&b);
        for s in spans {
            assert_eq!((&s.body, &s.edge), (&source.body, &source.edge));
            if s.visibility == Visibility::Hidden {
                assert_eq!(s.occluders, vec![owner.clone()]);
            } else {
                assert!(s.occluders.is_empty());
            }
        }
    }
    #[test]
    fn graph_hlr_actual_roof_and_planar_multi_owner_events() {
        let b = roof("roof", false);
        let plane = sheet("plane", [[4., 1.], [8., 1.], [8., 5.], [4., 5.]], 4.);
        let view = ProjectionFrame::new(ProjectionView::Top).unwrap();
        let source = line(&view, [-4., -2.], [12., 6.], 41. / 16.);
        let r = roof_owner(&b);
        let p = FaceOccluder {
            body: plane.id.clone(),
            face: plane.faces[0].id.clone(),
        };
        let bodies = [b, plane];
        let spans = classify_projected_edges(&[source.clone()], &bodies, &view, T).unwrap();
        assert_eq!(
            sig(&spans),
            [
                (0., 0.375, Visibility::Visible),
                (0.375, 0.5, Visibility::Hidden),
                (0.5, 0.625, Visibility::Hidden),
                (0.625, 0.75, Visibility::Hidden),
                (0.75, 1., Visibility::Visible)
            ]
        );
        assert_eq!(spans[1].occluders, vec![r.clone()]);
        assert_eq!(spans[2].occluders, vec![p.clone(), r]);
        assert_eq!(spans[3].occluders, vec![p]);
        assert_eq!(
            spans,
            classify_projected_edges(&[source], &[bodies[1].clone(), bodies[0].clone()], &view, T)
                .unwrap()
        );
    }
    #[test]
    fn graph_hlr_tangent_and_nonrepresentable_depth_event() {
        let b = roof("roof", false);
        let view = ProjectionFrame::new(ProjectionView::Top).unwrap();
        let tangent = line(&view, [0., 0.], [8., 4.], 3.);
        let spans = classify_projected_edges(&[tangent], &[b.clone()], &view, T).unwrap();
        assert_eq!(sig(&spans), [(0., 1., Visibility::Visible)]);
        let irrational = line(&view, [0., 0.], [8., 4.], 2.5);
        assert!(matches!(
            classify_projected_edges(&[irrational], &[b], &view, T),
            Err(BrepV2Error::UnsupportedDegeneracy { .. })
        ));
    }
    #[test]
    fn graph_hlr_actual_constant_depth_circle_and_cardinal_footprint_coverage() {
        use crate::brep::v2::{primitives::create_cylinder, RigidPlacement};
        let b = roof("roof", false);
        let view = ProjectionFrame::new(ProjectionView::Top).unwrap();
        let circle = |x: f64, z: f64| {
            let source = create_cylinder(
                BodyId("actual circular master".into()),
                RigidPlacement::try_from(Plane {
                    origin: Vec3::new(x, 2., z),
                    ..Plane::xy()
                })
                .unwrap(),
                1.,
                1.,
            )
            .unwrap();
            project_body_edges_exact(&source, &view, T)
                .unwrap()
                .into_iter()
                .find(|e| matches!(e.curve,ProjectedCurve::Conic{center,..} if center[2]==z))
                .expect("actual cylinder lower circle")
        };
        let below = circle(4., 1.);
        let spans = classify_projected_edges(&[below], &[b.clone()], &view, T).unwrap();
        assert_eq!(sig(&spans), [(0., TAU, Visibility::Hidden)]);
        assert_eq!(spans[0].occluders, vec![roof_owner(&b)]);
        let above = circle(4., 7.);
        assert_eq!(
            sig(&classify_projected_edges(&[above], &[b.clone()], &view, T).unwrap()),
            [(0., TAU, Visibility::Visible)]
        );
        let cardinal = circle(0., 1.);
        let spans = classify_projected_edges(&[cardinal], &[b.clone()], &view, T).unwrap();
        assert_eq!(
            sig(&spans),
            [
                (0., Q, Visibility::Hidden),
                (Q, 3. * Q, Visibility::Visible),
                (3. * Q, TAU, Visibility::Hidden)
            ]
        );
        // Noncardinal silhouette transitions and unresolved intermediate
        // graph depth never become guessed arc classifications.
        assert!(classify_projected_edges(&[circle(0.5, 1.)], &[b.clone()], &view, T).is_err());
        assert!(classify_projected_edges(&[circle(4., 2.5)], &[b], &view, T).is_err());
    }
}
