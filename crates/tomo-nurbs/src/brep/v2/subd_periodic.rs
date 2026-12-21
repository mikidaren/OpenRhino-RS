//! Candidate closed regular periodic tensor-patch certificate.
//! Preflight draft only until I1 main merge.
use super::*;
use crate::brep::v2::{self as v2, projection::Dyadic as D};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;

type Grid = Vec<Vec<usize>>;
type Pair = [f64; 2];
type Span = [Pair; 4];
type Cubic = [[Vec3; 4]; 4];

fn d(x: f64) -> R<D> {
    D::from_f64(x)
}
fn cross(a: Pair, b: Pair) -> R<D> {
    d(a[0])?.mul(d(b[1])?)?.sub(d(a[1])?.mul(d(b[0])?)?)
}
fn sub(a: Pair, b: Pair) -> R<Pair> {
    Ok([
        d(a[0])?.sub(d(b[0])?)?.to_f64()?,
        d(a[1])?.sub(d(b[1])?)?.to_f64()?,
    ])
}
fn product_equal(a: f64, b: f64, c: f64) -> R<bool> {
    Ok(d(a)?.mul(d(b)?)?.sub(d(c)?)?.significand == 0)
}
fn axis_normalized(p: Pair) -> bool {
    p.iter().all(|v| v.is_finite()) && p != [0., 0.]
}
fn half(p: Pair) -> bool {
    p[1] < 0. || (p[1] == 0. && p[0] < 0.)
}
fn ray_less(a: Pair, b: Pair) -> R<bool> {
    check_pair(a)?;
    check_pair(b)?;
    if half(a) != half(b) {
        Ok(!half(a) && half(b))
    } else {
        Ok(cross(a, b)?.significand > 0)
    }
}
fn check_pair(p: Pair) -> R<()> {
    if axis_normalized(p) {
        Ok(())
    } else {
        Err(bad("zero or nonfinite polar ray"))
    }
}
fn knot_c2(a: Span, b: Span) -> R<bool> {
    if a[3] != b[0] {
        return Ok(false);
    }
    for k in 0..2 {
        let a1 = d(a[3][k])?.sub(d(a[2][k])?)?;
        let b1 = d(b[1][k])?.sub(d(b[0][k])?)?;
        let a2 = a1.sub(d(a[2][k])?.sub(d(a[1][k])?)?)?;
        let b2 = d(b[2][k])?.sub(d(b[1][k])?)?.sub(b1)?;
        if a1.sub(b1)?.significand != 0 || a2.sub(b2)?.significand != 0 {
            return Ok(false);
        }
    }
    Ok(true)
}
// Positive Bernstein coefficients of det(P,P') on degree 5 give a
// globally strictly increasing polar angle, not sampled regularity.
fn positive_polar(span: Span, center: Pair) -> R<()> {
    let mut p = [[0.; 2]; 4];
    for i in 0..4 {
        p[i] = sub(span[i], center)?;
    }
    if cross(p[0], p[3])?.significand <= 0 {
        return Err(bad("polar span must occupy a sector strictly below pi"));
    }
    for z in p {
        if cross(p[0], z)?.significand < 0 || cross(z, p[3])?.significand < 0 {
            return Err(bad("polar control outside its endpoint sector"));
        }
    }
    let mut deriv = [[0.; 2]; 3];
    for j in 0..3 {
        deriv[j] = sub(p[j + 1], p[j])?;
    }
    let c3 = [1., 3., 3., 1.];
    let c2 = [1., 2., 1.];
    for k in 0..6 {
        let mut s = D::ZERO;
        for i in 0..4 {
            for j in 0..3 {
                if i + j == k {
                    s = s.add(cross(p[i], deriv[j])?.mul(d(c3[i] * c2[j])?)?)?;
                }
            }
        }
        if s.significand <= 0 {
            return Err(bad("angular derivative is not globally strictly positive"));
        }
    }
    Ok(())
}
fn polar_loop(spans: &[Span], center: Pair) -> R<()> {
    let mut wraps = 0usize;
    if spans.len() < 4 {
        return Err(bad(
            "periodic loop requires at least four non-aliasing spans",
        ));
    }
    for i in 0..spans.len() {
        let a = spans[i];
        let b = spans[(i + 1) % spans.len()];
        if !knot_c2(a, b)? {
            return Err(bad("periodic cubic seam is not exact C2"));
        }
        positive_polar(a, center)?;
        if !ray_less(sub(a[0], center)?, sub(a[3], center)?)? {
            wraps += 1;
        }
    }
    if wraps != 1 {
        return Err(bad("polar loop must wind exactly once"));
    }
    Ok(())
}
fn surface_ok(s: &NurbsSurface) -> bool {
    (s.degree_u, s.degree_v, s.num_u, s.num_v) == (3, 3, 4, 4)
        && s.knots_u == KNOTS
        && s.knots_v == KNOTS
        && s.control_points.len() == 16
        && s.control_points
            .iter()
            .all(|p| p.weight == 1. && [p.pos.x, p.pos.y, p.pos.z].into_iter().all(f64::is_finite))
}
pub(in crate::brep::v2) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        && (16..=64).contains(&b.faces.len())
        && b.faces
            .iter()
            .all(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface} if surface_ok(surface)))
}
fn cubic(s: &NurbsSurface) -> Cubic {
    std::array::from_fn(|i| std::array::from_fn(|j| s.control_points[i * 4 + j].pos))
}
fn uv_side(c: &Coedge) -> Option<usize> {
    let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    if let PCurve2D::Line { start, end, domain } = c.pcurve {
        if domain == UNIT {
            return (0..4).find(|&i| start == uv[i] && end == uv[(i + 1) % 4]);
        }
    }
    None
}
fn face_grid(b: &BrepBodyV2) -> R<(Grid, Vec<Cubic>)> {
    if !candidate(b)
        || b.edges.len() != 2 * b.faces.len()
        || b.vertices.len() != b.faces.len()
        || b.loops.len() != b.faces.len()
        || b.coedges.len() != 4 * b.faces.len()
    {
        return Err(bad("closed regular periodic incidence counts required"));
    }
    let loops = b
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let cs = b
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let edges = b
        .edges
        .iter()
        .map(|e| (&e.id, e))
        .collect::<BTreeMap<_, _>>();
    let vs = b
        .vertices
        .iter()
        .map(|v| (&v.id, v.position))
        .collect::<BTreeMap<_, _>>();
    let mut vertex_uses = BTreeMap::<VertexId, BTreeSet<usize>>::new();
    let mut coords = BTreeSet::new();
    for v in &b.vertices {
        let k =
            [v.position.x, v.position.y, v.position.z]
                .map(|x| if x == 0. { 0 } else { x.to_bits() });
        if !coords.insert(k) {
            return Err(bad("duplicate physical periodic knot vertex"));
        }
    }
    let mut owner = BTreeMap::new();
    let mut faces = Vec::new();
    let mut face_cs = Vec::new();
    for (fi, f) in b.faces.iter().enumerate() {
        if f.orientation != Orientation::Forward
            || f.domain != (SurfaceDomain { u: UNIT, v: UNIT })
            || !f.inner_loops.is_empty()
        {
            return Err(bad("periodic face must be full natural forward cubic span"));
        }
        let Surface3D::NurbsSurface { surface } = &f.surface else {
            unreachable!()
        };
        faces.push(cubic(surface));
        let lp = loops
            .get(
                f.outer_loop
                    .as_ref()
                    .ok_or_else(|| bad("missing periodic outer ring"))?,
            )
            .ok_or_else(|| bad("missing owner loop"))?;
        if lp.coedges.len() != 4 {
            return Err(bad("periodic natural face requires four trims"));
        }
        let borders = sides(surface);
        let mut side = [None; 4];
        for cid in &lp.coedges {
            let c = *cs.get(cid).ok_or_else(|| bad("missing coedge"))?;
            let k = uv_side(c).ok_or_else(|| bad("non-natural periodic UV trim"))?;
            if side[k].replace(c).is_some() || owner.insert(cid, (fi, k)).is_some() {
                return Err(bad("duplicate periodic chart owner"));
            }
            let e = edges
                .get(&c.edge)
                .ok_or_else(|| bad("missing border master"))?;
            vertex_uses
                .entry(if c.orientation == Orientation::Forward {
                    e.start.clone()
                } else {
                    e.end.clone()
                })
                .or_default()
                .insert(fi);
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                return Err(bad("periodic border requires cubic master"));
            };
            if e.domain != UNIT
                || curve.degree != 3
                || curve.knots != KNOTS
                || curve.closed
                || curve.control_points.len() != 4
                || curve.control_points.iter().any(|p| p.weight != 1.)
            {
                return Err(bad("invalid periodic master"));
            }
            let mut cp = borders[k];
            if c.orientation == Orientation::Reversed {
                cp.reverse();
            }
            if !curve.control_points.iter().zip(cp).all(|(p, v)| p.pos == v)
                || vs.get(&e.start) != Some(&cp[0])
                || vs.get(&e.end) != Some(&cp[3])
            {
                return Err(bad("master not exact natural isocurve"));
            }
        }
        face_cs.push(
            side.map(|s| s.ok_or_else(|| bad("missing trim side")))
                .into_iter()
                .collect::<R<Vec<_>>>()?,
        );
    }
    if vertex_uses.len() != b.vertices.len() || vertex_uses.values().any(|v| v.len() != 4) {
        return Err(bad(
            "periodic knot is not exactly four distinct source owners",
        ));
    }
    let mut nbr = vec![[0; 4]; faces.len()];
    for (i, row) in face_cs.iter().enumerate() {
        for (k, c) in row.iter().enumerate() {
            let tw = c.twin.as_ref().ok_or_else(|| bad("open periodic seam"))?;
            let &(j, side) = owner.get(tw).ok_or_else(|| bad("missing twin owner"))?;
            if side != (k + 2) % 4 || j == i {
                return Err(bad("periodic charts do not align opposite natural sides"));
            }
            nbr[i][k] = j;
        }
    }
    let cycle = |dir: usize| -> R<Vec<usize>> {
        let mut a = vec![0];
        let mut i = nbr[0][dir];
        while i != 0 {
            if a.contains(&i) || a.len() >= 16 {
                return Err(bad("irregular periodic cycle"));
            }
            a.push(i);
            i = nbr[i][dir];
        }
        if a.len() < 4 {
            return Err(bad("aliased periodic grid"));
        }
        Ok(a)
    };
    let u = cycle(1)?;
    let v = cycle(2)?;
    let (nu, nv) = (u.len(), v.len());
    if nu * nv != faces.len() {
        return Err(bad("periodic grid does not cover all faces"));
    }
    let mut grid = vec![vec![0; nv]; nu];
    let mut seen = BTreeSet::new();
    for j in 0..nv {
        let mut i = v[j];
        for row in &mut grid {
            row[j] = i;
            if !seen.insert(i) {
                return Err(bad("twisted or repeated periodic cell"));
            }
            i = nbr[i][1];
        }
        if i != v[j] {
            return Err(bad("periodic horizontal wrap mismatch"));
        }
    }
    for i in 0..nu {
        for j in 0..nv {
            let k = grid[i][j];
            if nbr[k]
                != [
                    grid[i][(j + nv - 1) % nv],
                    grid[(i + 1) % nu][j],
                    grid[i][(j + 1) % nv],
                    grid[(i + nu - 1) % nu][j],
                ]
            {
                return Err(bad("periodic grid seam incidence mismatch"));
            }
        }
    }
    Ok((grid, faces))
}
pub(in crate::brep::v2) struct PeriodicProof {
    pub angular: Vec<Span>,
    pub meridian: Vec<Span>,
}
fn try_factors(grid: &Grid, faces: &[Cubic], jref: usize, kref: usize) -> R<PeriodicProof> {
    let angular = grid
        .iter()
        .map(|r| {
            std::array::from_fn(|i| {
                let p = faces[r[jref]][i][kref];
                [p.x, p.y]
            })
        })
        .collect::<Vec<Span>>();
    let (ui, ci, axis) = angular
        .iter()
        .enumerate()
        .find_map(|(i, a)| {
            a.iter()
                .enumerate()
                .find_map(|(k, p)| p.iter().position(|&x| x != 0.).map(|axis| (i, k, axis)))
        })
        .ok_or_else(|| bad("zero angular factor"))?;
    let divisor = angular[ui][ci][axis];
    let mut meridian = Vec::<Span>::new();
    for j in 0..grid[0].len() {
        let mut row = [[0.; 2]; 4];
        for k in 0..4 {
            let p = faces[grid[ui][j]][ci][k];
            let x = if axis == 0 { p.x } else { p.y };
            let r = x / divisor;
            if !(r > 0. && r.is_finite() && product_equal(divisor, r, x)?) {
                return Err(bad("nonrepresentable positive radial factor"));
            }
            row[k] = [r, p.z];
        }
        meridian.push(row);
    }
    for i in 0..grid.len() {
        for j in 0..grid[0].len() {
            for k in 0..4 {
                for l in 0..4 {
                    let p = faces[grid[i][j]][k][l];
                    let a = angular[i][k];
                    let m = meridian[j][l];
                    if p.z != m[1]
                        || !product_equal(a[0], m[0], p.x)?
                        || !product_equal(a[1], m[0], p.y)?
                    {
                        return Err(bad(
                            "cubic control net is not an exact separable angular/profile product",
                        ));
                    }
                }
            }
        }
    }
    polar_loop(&angular, [0., 0.])?;
    let midpoint = |axis: usize| -> R<f64> {
        let lo = meridian
            .iter()
            .map(|p| p[0][axis])
            .fold(f64::INFINITY, f64::min);
        let hi = meridian
            .iter()
            .map(|p| p[0][axis])
            .fold(f64::NEG_INFINITY, f64::max);
        d(lo)?.add(d(hi)?)?.mul(d(0.5)?)?.to_f64()
    };
    polar_loop(&meridian, [midpoint(0)?, midpoint(1)?])?;
    Ok(PeriodicProof { angular, meridian })
}
pub(in crate::brep::v2) fn certificate(b: &BrepBodyV2, t: f64) -> R<PeriodicProof> {
    if !t.is_finite() || t <= 0. {
        return Err(bad("invalid periodic body tolerance"));
    }
    let (grid, faces) = face_grid(b)?;
    for j in 0..grid[0].len() {
        for k in 0..4 {
            if let Ok(p) = try_factors(&grid, &faces, j, k) {
                return Ok(p);
            }
        }
    }
    Err(bad(
        "no exactly representable embedded periodic polar product",
    ))
}

// Exact polynomial coefficients and common-denominator antiderivatives.
// All accepted dyadics are accumulated with checked integer arithmetic;
// only the final analytic rational quotient is rounded to binary64.
type Poly = Vec<D>;
const COMMON: f64 = 27720.; // lcm(1..=12)
fn p_add(a: &Poly, b: &Poly, subtract: bool) -> R<Poly> {
    let mut p = vec![D::ZERO; a.len().max(b.len())];
    for (i, x) in p.iter_mut().enumerate() {
        let u = a.get(i).copied().unwrap_or(D::ZERO);
        let v = b.get(i).copied().unwrap_or(D::ZERO);
        *x = if subtract { u.sub(v)? } else { u.add(v)? };
    }
    Ok(p)
}
fn p_mul(a: &Poly, b: &Poly) -> R<Poly> {
    let mut p = vec![D::ZERO; a.len() + b.len() - 1];
    for i in 0..a.len() {
        for j in 0..b.len() {
            p[i + j] = p[i + j].add(a[i].mul(b[j])?)?;
        }
    }
    Ok(p)
}
fn p_deriv(a: &Poly) -> R<Poly> {
    (1..a.len()).map(|i| a[i].mul(d(i as f64)?)).collect()
}
fn p_cubic(s: Span, k: usize) -> R<Poly> {
    let p = [d(s[0][k])?, d(s[1][k])?, d(s[2][k])?, d(s[3][k])?];
    Ok(vec![
        p[0],
        p[1].sub(p[0])?.mul(d(3.)?)?,
        p[2].sub(p[1].mul(d(2.)?)?)?.add(p[0])?.mul(d(3.)?)?,
        p[3].sub(p[2].mul(d(3.)?)?)?
            .add(p[1].mul(d(3.)?)?)?
            .sub(p[0])?,
    ])
}
fn p_integral(p: &Poly) -> R<D> {
    if p.len() > 12 {
        return Err(bad("periodic integration polynomial outside degree budget"));
    }
    let mut sum = D::ZERO;
    for (i, v) in p.iter().enumerate() {
        sum = sum.add(v.mul(d(COMMON / (i + 1) as f64)?)?)?;
    }
    Ok(sum)
}
impl PeriodicProof {
    pub(in crate::brep::v2) fn moments(
        &self,
        b: &BrepBodyV2,
        t: f64,
    ) -> R<v2::measure::SolidMoments> {
        let (mut p0, mut px, mut py) = (D::ZERO, D::ZERO, D::ZERO);
        for s in &self.angular {
            let x = p_cubic(*s, 0)?;
            let y = p_cubic(*s, 1)?;
            let w = p_add(&p_mul(&x, &p_deriv(&y)?)?, &p_mul(&y, &p_deriv(&x)?)?, true)?;
            p0 = p0.add(p_integral(&w)?)?;
            px = px.add(p_integral(&p_mul(&x, &w)?)?)?;
            py = py.add(p_integral(&p_mul(&y, &w)?)?)?;
        }
        let (mut q10, mut q20, mut q11) = (D::ZERO, D::ZERO, D::ZERO);
        for s in &self.meridian {
            let r = p_cubic(*s, 0)?;
            let z = p_cubic(*s, 1)?;
            let dz = p_deriv(&z)?;
            let r2 = p_mul(&r, &r)?;
            let r3 = p_mul(&r2, &r)?;
            q10 = q10.add(p_integral(&p_mul(&r2, &dz)?)?)?;
            q20 = q20.add(p_integral(&p_mul(&r3, &dz)?)?)?;
            q11 = q11.add(p_integral(&p_mul(&p_mul(&r2, &z)?, &dz)?)?)?;
        }
        if p0.significand <= 0 || q10.significand <= 0 {
            return Err(bad("periodic volume not strictly positive"));
        }
        // p*,q* are exact numerators over COMMON. The first radial
        // integral has an additional factor 1/2, second 1/3.
        let v = p0.mul(q10)?.to_f64()? / (2. * COMMON * COMMON);
        if !(v.is_normal() && v > 0.) {
            return Err(bad("unrepresentable periodic mass"));
        }
        let p0 = p0.to_f64()?;
        let q10 = q10.to_f64()?;
        let q20 = q20.to_f64()?;
        // Compute centroid from analytic ratios directly: a dimensionful
        // first moment can underflow before dividing by a finite volume.
        let ratio = 2. * (q20 / q10) / 3.;
        let local = Vec3::new(
            (px.to_f64()? / p0) * ratio,
            (py.to_f64()? / p0) * ratio,
            q11.to_f64()? / q10,
        );
        if ![local.x, local.y, local.z].into_iter().all(f64::is_finite) {
            return Err(bad("nonfinite periodic centroid"));
        }
        let relative = b.placement.world_vector(local)?;
        // Separate placement translation so small coordinates are not
        // rounded away at large survey datum. Source bound is only used
        // for the precision budget, not for metric evaluation.
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for vertex in &b.vertices {
            for (i, x) in [vertex.position.x, vertex.position.y, vertex.position.z]
                .into_iter()
                .enumerate()
            {
                lo[i] = lo[i].min(x);
                hi[i] = hi[i].max(x);
            }
        }
        let feature = (0..3).map(|i| hi[i] - lo[i]).fold(f64::INFINITY, f64::min);
        if !feature.is_finite() || feature <= 0. {
            return Err(bad("periodic knot extent collapses"));
        }
        let centroid = v2::measure::placed(
            b.placement.frame().origin,
            relative,
            (feature * 1e-6).min(1e-6).min(t),
        )?;
        Ok(v2::measure::SolidMoments {
            volume: v,
            centroid,
        })
    }
}

/// Verify that all per-face stencils describe one coherent, complete
/// periodic cage. This is separate from persisted geometric certification.
pub(super) fn certify_source_spans(spans: &[RegularSubdSpan]) -> R<()> {
    if !(16..=64).contains(&spans.len()) {
        return Err(bad("bounded complete periodic cage requires 16..64 faces"));
    }
    let mut owner = BTreeMap::<(usize, usize), Vec<(usize, usize, usize, usize)>>::new();
    let mut faces = BTreeSet::new();
    for (i, s) in spans.iter().enumerate() {
        if !faces.insert(s.source_face) || s.corners.iter().collect::<BTreeSet<_>>().len() != 4 {
            return Err(bad("duplicate source face/corner"));
        }
        for k in 0..4 {
            let a = s.corners[k];
            let z = s.corners[(k + 1) % 4];
            owner
                .entry((a.min(z), a.max(z)))
                .or_default()
                .push((i, k, a, z));
        }
    }
    let mut nbr = vec![[usize::MAX; 4]; spans.len()];
    for pair in owner.values() {
        let [(i, k, a, z), (j, l, x, y)] = pair.as_slice() else {
            return Err(bad("not a complete manifold source cage"));
        };
        if *i == *j || *l != (*k + 2) % 4 || a != y || z != x {
            return Err(bad(
                "source periodic natural charts lack opposite owned edge",
            ));
        }
        nbr[*i][*k] = *j;
        nbr[*j][*l] = *i;
    }
    let walk = |k: usize| -> R<Vec<usize>> {
        let mut a = vec![0];
        let mut i = nbr[0][k];
        while i != 0 {
            if i >= spans.len() || a.contains(&i) || a.len() >= 16 {
                return Err(bad("invalid source periodic cycle"));
            }
            a.push(i);
            i = nbr[i][k];
        }
        if a.len() < 4 {
            return Err(bad("source periodic stencil aliases"));
        }
        Ok(a)
    };
    let u = walk(1)?;
    let v = walk(2)?;
    let (nu, nv) = (u.len(), v.len());
    if nu * nv != spans.len() {
        return Err(bad("source periodic grid incomplete"));
    }
    let mut grid = vec![vec![0; nv]; nu];
    let mut seen = BTreeSet::new();
    for j in 0..nv {
        let mut i = v[j];
        for row in &mut grid {
            if i >= spans.len() || !seen.insert(i) {
                return Err(bad("periodic source cell repeats"));
            }
            row[j] = i;
            i = nbr[i][1];
        }
        if i != v[j] {
            return Err(bad("source horizontal wrap mismatch"));
        }
    }
    let vertex = |i: usize, j: usize| spans[grid[i % nu][j % nv]].corners[0];
    let control = |i: usize, j: usize| spans[grid[i % nu][j % nv]].controls[1][1];
    let mut unique = BTreeSet::new();
    for i in 0..nu {
        for j in 0..nv {
            let s = &spans[grid[i][j]];
            if !unique.insert(vertex(i, j))
                || s.corners
                    != [
                        vertex(i, j),
                        vertex(i + 1, j),
                        vertex(i + 1, j + 1),
                        vertex(i, j + 1),
                    ]
            {
                return Err(bad("source periodic corner bijection mismatch"));
            }
            for a in 0..4 {
                for z in 0..4 {
                    if s.controls[a][z] != control(i + nu + a - 1, j + nv + z - 1) {
                        return Err(bad(
                            "source patch stencils do not describe the same periodic cage",
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn source() -> Vec<RegularSubdSpan> {
        let q = [[3., 0.], [0., 3.], [-3., 0.], [0., -3.]];
        let rz = [[2.75, 0.], [2., 0.75], [1.25, 0.], [2., -0.75]];
        let v = |u: usize, v: usize| {
            let p = q[u % 4];
            let r = rz[v % 4];
            Vec3::new(p[0] * r[0], p[1] * r[0], r[1])
        };
        let ix = |i: usize, j: usize| 4 * (i % 4) + j % 4;
        let mut out = vec![];
        for i in 0..4 {
            for j in 0..4 {
                out.push(RegularSubdSpan {
                    source_face: ix(i, j),
                    corners: [ix(i, j), ix(i + 1, j), ix(i + 1, j + 1), ix(i, j + 1)],
                    controls: std::array::from_fn(|a| {
                        std::array::from_fn(|z| v(i + a + 3, j + z + 3))
                    }),
                });
            }
        }
        out
    }
    #[test]
    fn periodic_source_and_persisted_tampering_refuse() {
        let spans = source();
        let mut bads = spans.clone();
        bads[0].controls[0][0].x += 0.125;
        assert!(regular_subd_limit_closed(BodyId("incoherent".into()), &bads, 1e-9).is_err());
        let b =
            regular_subd_limit_closed(BodyId("periodic-negative".into()), &spans, 1e-9).unwrap();
        let mut altered = b.clone();
        if let Surface3D::NurbsSurface { surface } = &mut altered.faces[0].surface {
            surface.control_points[5].pos.x = surface.control_points[5].pos.x.next_up();
        }
        assert!(validate::validate(&altered, 1e-9).is_err());
        let mut altered = b.clone();
        if let Curve3D::NurbsCurve { curve } = &mut altered.edges[0].curve {
            curve.control_points[1].pos.x = curve.control_points[1].pos.x.next_up();
        }
        assert!(validate::validate(&altered, 1e-9).is_err());
        let mut altered = b.clone();
        altered.coedges[0].twin = None;
        assert!(validate::validate(&altered, 1e-9).is_err());
        let proof = certificate(&b, 1e-9).unwrap();
        let mut loop2 = proof.angular.clone();
        loop2.extend(proof.angular);
        assert!(polar_loop(&loop2, [0., 0.]).is_err());
    }
    #[test]
    fn i2_exact_periodic_draft() {
        let spans = source();
        let b = regular_subd_limit_closed(BodyId("periodic-draft".into()), &spans, 1e-9).unwrap();
        assert_eq!(
            (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.coedges.len()
            ),
            (16, 32, 16, 64)
        );
        let m = v2::measure::volume_centroid(&b, 1e-9).unwrap();
        assert!(
            (m.volume - 37.21).abs() < 1e-9 && m.centroid.length() < 1e-9,
            "{:?}",
            m
        );
        let a = v2::measure::spline_area_bounds(&b, 1e-9, 0.1).unwrap();
        assert!(
            a.lower <= 117.33611698822371 && a.upper >= 117.33611698822371,
            "{:?}",
            a
        );
        for schema in [
            v2::step_io::StepSchema::Ap214,
            v2::step_io::StepSchema::Ap242,
        ] {
            let step = v2::step_io::write_step(&b, schema).unwrap();
            let back = v2::step_io::read_step(&step).unwrap();
            assert_eq!(back, b);
            assert_eq!(v2::step_io::write_step(&back, schema).unwrap(), step);
            let bad = step.replacen("=SURFACE_CURVE(", "=SEAM_CURVE(", 1);
            assert!(v2::step_io::read_step(&bad).is_err());
        }
    }
}
