//! Certified sections between analytic supports and native rational patches.
//! The first admitted family is an exact isoparametric crossing of a finite
//! analytic plane and a full clamped tensor Bézier patch. The signed plane
//! numerator is formed from all homogeneous controls, not samples. The
//! strictly signed transverse derivative and a common interior zero certify
//! all of the section; finite-rectangle ownership is checked separately.
use crate::brep::v2::{
    BrepV2Error, Curve3D, PCurve2D, ParameterRange, RigidPlacement, Surface3D, SurfaceDomain,
    WeightedUv,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::{Plane, Vec3};

type Result<T> = std::result::Result<T, BrepV2Error>;
const OP: &str = "boolean.exact_mixed_ssi";
const MAX_DEGREE: usize = 12;

fn unsupported(why: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: why.into(),
    }
}
fn degenerate(why: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: why.into(),
    }
}
fn precision() -> BrepV2Error {
    unsupported(
        "exact mixed section arithmetic exceeds the dyadic budget or result is not representable",
    )
}

/// The fixed coordinate of the intersection in the original NURBS chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsoAxis {
    U,
    V,
}

/// The end edges of the finite analytic plane, in order along the master.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneSeamDirection {
    UMinToUMax,
    UMaxToUMin,
    VMinToVMax,
    VMaxToVMin,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixedPlaneSection {
    pub master: Curve3D,
    pub nurbs_pcurve: PCurve2D,
    pub plane_pcurve: PCurve2D,
    /// In the low/high order of the cut axis. Exact restrictions in
    /// the original chart, or the disclosed affine source_cut_chart.
    pub nurbs_subpatches: [NurbsSurface; 2],
    pub axis: IsoAxis,
    pub cut_parameter: f64,
    /// When a split has an exact spatial section but its source parameter
    /// is not binary64, this is the exact affine chart substituted for the
    /// original cut axis. The original chart maps affinely onto this range;
    /// the cut parameter and source pcurve use this stated chart.
    pub source_cut_chart: Option<ParameterRange>,
    pub plane_side: PlaneSeamDirection,
}

// Exact bounded dyadics. In particular, two unrepresentable products may
// cancel to an exact zero; requiring each intermediate to be a binary64
// would reject valid oblique charts. Bounded i128 arithmetic fails closed
// on any needed coefficient outside the available significand domain.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Dy(i128, i32);
impl Dy {
    const ZERO: Self = Self(0, 0);
    const ONE: Self = Self(1, 0);
    fn new(m: i128, e: i32) -> Self {
        if m == 0 {
            return Self::ZERO;
        }
        let k = m.trailing_zeros();
        Self(m >> k, e + k as i32)
    }
    fn read(x: f64) -> Result<Self> {
        if !x.is_finite() {
            return Err(precision());
        }
        let x = x.to_bits();
        let q = ((x >> 52) & 0x7ff) as i32;
        let a = (x & ((1u64 << 52) - 1)) as i128;
        let (m, e) = if q == 0 {
            (a, -1074)
        } else {
            (a | (1i128 << 52), q - 1023 - 52)
        };
        Ok(Self::new(if x >> 63 == 0 { m } else { -m }, e))
    }
    fn binary64(self) -> Result<f64> {
        if self.0 == 0 {
            return Ok(0.);
        }
        let m = self.0.unsigned_abs();
        let n = 128 - m.leading_zeros();
        let top = self.1 + n as i32 - 1;
        if n > 53 || top > 1023 || self.1 < -1074 {
            return Err(precision());
        }
        let sign = u64::from(self.0 < 0) << 63;
        let bits = if top >= -1022 {
            let mantissa = ((m as u64) << (53 - n)) & ((1u64 << 52) - 1);
            (((top + 1023) as u64) << 52) | mantissa
        } else {
            (m as u64) << (self.1 + 1074)
        };
        Ok(f64::from_bits(sign | bits))
    }
    fn neg(self) -> Result<Self> {
        Ok(Self(self.0.checked_neg().ok_or_else(precision)?, self.1))
    }
    fn add(self, b: Self) -> Result<Self> {
        if self.0 == 0 {
            return Ok(b);
        }
        if b.0 == 0 {
            return Ok(self);
        }
        let e = self.1.min(b.1);
        let shifted = |a: Self| {
            a.0.checked_mul(1i128.checked_shl((a.1 - e) as u32).filter(|&k| k > 0)?)
        };
        let a = shifted(self).ok_or_else(precision)?;
        let b = shifted(b).ok_or_else(precision)?;
        Ok(Self::new(a.checked_add(b).ok_or_else(precision)?, e))
    }
    fn sub(self, b: Self) -> Result<Self> {
        self.add(b.neg()?)
    }
    fn mul(self, b: Self) -> Result<Self> {
        Ok(Self::new(
            self.0.checked_mul(b.0).ok_or_else(precision)?,
            self.1 + b.1,
        ))
    }
    fn div(self, b: Self) -> Result<Self> {
        if b.0 == 0 || self.0.checked_rem(b.0) != Some(0) {
            return Err(precision());
        }
        Ok(Self::new(
            self.0.checked_div(b.0).ok_or_else(precision)?,
            self.1 - b.1,
        ))
    }
    fn sign(self) -> i128 {
        self.0.signum()
    }
}
fn det(a: Dy, b: Dy, c: Dy, d: Dy) -> Result<Dy> {
    a.mul(d)?.sub(b.mul(c)?)
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn dyvec(v: Vec3) -> Result<[Dy; 3]> {
    let [x, y, z] = xyz(v);
    Ok([Dy::read(x)?, Dy::read(y)?, Dy::read(z)?])
}
fn dot(a: [Dy; 3], b: [Dy; 3]) -> Result<Dy> {
    a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)
}
fn cross(a: [Dy; 3], b: [Dy; 3]) -> Result<[Dy; 3]> {
    Ok([
        det(a[1], a[2], b[1], b[2])?,
        det(a[2], a[0], b[2], b[0])?,
        det(a[0], a[1], b[0], b[1])?,
    ])
}
fn ordered(d: ParameterRange) -> bool {
    d.min.is_finite() && d.max.is_finite() && d.min < d.max && (d.max - d.min).is_finite()
}
fn clamped_knots(n: usize, k: &[f64]) -> Result<ParameterRange> {
    if k.len() != 2 * (n + 1) {
        return Err(unsupported(
            "requires one full clamped Bézier span per axis",
        ));
    }
    let d = ParameterRange {
        min: k[0],
        max: k[n + 1],
    };
    if !ordered(d) || k[..=n].iter().any(|&x| x != d.min) || k[n + 1..].iter().any(|&x| x != d.max)
    {
        return Err(unsupported("invalid or unclamped authored Bézier domain"));
    }
    Ok(d)
}
fn bezier_knots(degree: usize, d: ParameterRange) -> Vec<f64> {
    [vec![d.min; degree + 1], vec![d.max; degree + 1]].concat()
}
#[derive(Clone, Copy)]
struct Chart {
    o: [Dy; 3],
    x: [Dy; 3],
    y: [Dy; 3],
    n: [Dy; 3],
    i: usize,
    j: usize,
    m: Dy,
}
impl Chart {
    fn new(frame: Plane) -> Result<Self> {
        RigidPlacement::try_from(frame)?;
        let (o, x, y) = (
            dyvec(frame.origin)?,
            dyvec(frame.x_axis)?,
            dyvec(frame.y_axis)?,
        );
        // Use the actual affine chart vectors, not a rounded display
        // normal that can differ after a rigid placement calculation.
        let n = cross(x, y)?;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let m = det(x[i], y[i], x[j], y[j])?;
            if m != Dy::ZERO {
                return Ok(Self {
                    o,
                    x,
                    y,
                    n,
                    i,
                    j,
                    m,
                });
            }
        }
        Err(degenerate("analytic plane chart is singular"))
    }
    fn signed(self, p: H) -> Result<Dy> {
        let v = |i: usize| p[i].sub(self.o[i].mul(p[3])?);
        dot(self.n, [v(0)?, v(1)?, v(2)?])
    }
    fn project(self, p: H) -> Result<WeightedUv> {
        let v = |i: usize| p[i].sub(self.o[i].mul(p[3])?);
        let (vx, vy) = (v(self.i)?, v(self.j)?);
        let u = det(vx, self.y[self.i], vy, self.y[self.j])?.div(self.m)?;
        let t = det(self.x[self.i], vx, self.x[self.j], vy)?.div(self.m)?;
        for i in 0..3 {
            if self.x[i].mul(u)?.add(self.y[i].mul(t)?)? != v(i)? {
                return Err(unsupported(
                    "section control does not reconstruct in analytic chart",
                ));
            }
        }
        Ok(WeightedUv {
            position: [u.div(p[3])?.binary64()?, t.div(p[3])?.binary64()?],
            weight: p[3].binary64()?,
        })
    }
}
type H = [Dy; 4];
fn homogeneous(p: ControlPoint) -> Result<H> {
    if !p.weight.is_finite() || p.weight <= 0. || xyz(p.pos).into_iter().any(|v| !v.is_finite()) {
        return Err(BrepV2Error::InvalidParameter {
            field: "NURBS control",
            reason: "expected finite positive-weight control".into(),
        });
    }
    let [a, b, c] = dyvec(p.pos)?;
    let w = Dy::read(p.weight)?;
    Ok([a.mul(w)?, b.mul(w)?, c.mul(w)?, w])
}
fn euclidean(q: H) -> Result<ControlPoint> {
    let [x, y, z, w] = q;
    let weight = w.binary64()?;
    if weight <= 0. {
        return Err(precision());
    }
    Ok(ControlPoint::new(
        Vec3::new(
            x.div(w)?.binary64()?,
            y.div(w)?.binary64()?,
            z.div(w)?.binary64()?,
        ),
        weight,
    ))
}
fn blend(a: Dy, b: Dy, t: Dy) -> Result<Dy> {
    a.add(t.mul(b.sub(a)?)?)
}
fn eval_row(row: &[Dy], t: Dy) -> Result<Dy> {
    let mut c = row.to_vec();
    for end in (1..c.len()).rev() {
        for i in 0..end {
            c[i] = blend(c[i], c[i + 1], t)?;
        }
    }
    Ok(c[0])
}
fn split_row(row: &[H], t: Dy) -> Result<(Vec<H>, Vec<H>, H)> {
    let mut v = row.to_vec();
    let mut low = vec![row[0]];
    let mut high = vec![row[row.len() - 1]];
    for n in (1..v.len()).rev() {
        for j in 0..n {
            for k in 0..4 {
                v[j][k] = blend(v[j][k], v[j + 1][k], t)?;
            }
        }
        low.push(v[0]);
        high.push(v[n - 1]);
    }
    high.reverse();
    Ok((low, high, v[0]))
}
fn fix_rows<T: Copy>(p: &[T], nu: usize, nv: usize, axis: IsoAxis) -> Vec<Vec<T>> {
    match axis {
        IsoAxis::V => p.chunks_exact(nv).map(<[T]>::to_vec).collect(),
        IsoAxis::U => (0..nv)
            .map(|j| (0..nu).map(|i| p[i * nv + j]).collect())
            .collect(),
    }
}
fn transpose<T: Copy>(rows: &[Vec<T>]) -> Vec<T> {
    (0..rows[0].len())
        .flat_map(|i| rows.iter().map(move |r| r[i]))
        .collect()
}
fn monotone_crossing(rows: &[Vec<Dy>]) -> Result<Option<i128>> {
    let order = rows[0][1].sub(rows[0][0])?.sign();
    if order == 0 {
        return Ok(None);
    }
    for row in rows {
        if row[0].sign() != -order || row[row.len() - 1].sign() != order {
            return Ok(None);
        }
        for a in row.windows(2) {
            if a[1].sub(a[0])?.sign() != order {
                return Ok(None);
            }
        }
    }
    Ok(Some(order))
}
fn root(rows: &[Vec<Dy>], sign: i128) -> Result<Dy> {
    let (mut lo, mut hi) = (Dy::ZERO, Dy::ONE);
    let half = Dy(1, -1);
    for _ in 0..52 {
        let mid = lo.add(hi)?.mul(half)?;
        let s = eval_row(&rows[0], mid)?.sign();
        if s == 0 {
            for row in rows.iter().skip(1) {
                if eval_row(row, mid)? != Dy::ZERO {
                    return Err(unsupported(
                        "not one common isoparametric zero across the control net",
                    ));
                }
            }
            return Ok(mid);
        }
        if s == sign {
            hi = mid
        } else {
            lo = mid
        }
    }
    Err(precision())
}
// For a linear homogeneous plane numerator the common root is a
// quotient of exact dyadics, not necessarily a dyadic itself. Retain the
// quotient through subdivision and require representable resulting poles.
fn linear_root(rows: &[Vec<Dy>]) -> Result<(Dy, Dy)> {
    if rows.iter().any(|row| row.len() != 2) {
        return Err(precision());
    }
    let mut n = rows[0][0].neg()?;
    let mut d = rows[0][1].sub(rows[0][0])?;
    if d.sign() < 0 {
        n = n.neg()?;
        d = d.neg()?;
    }
    if n.sign() <= 0 || d.sub(n)?.sign() <= 0 {
        return Err(precision());
    }
    for row in rows {
        if row[0].mul(d)?.add(row[1].sub(row[0])?.mul(n)?)? != Dy::ZERO {
            return Err(unsupported("not one common isoparametric zero across the control net"));
        }
    }
    Ok((n, d))
}

fn rational_blend(a: Dy, b: Dy, n: Dy, d: Dy) -> Result<Dy> {
    a.mul(d)?.add(b.sub(a)?.mul(n)?)?.div(d)
}

fn plane_seam(p: &[WeightedUv], d: SurfaceDomain) -> Result<Option<PlaneSeamDirection>> {
    let bounds = [d.u, d.v];
    for k in 0..2 {
        let b = bounds[k];
        if p.iter().all(|a| a.position[k] < b.min) || p.iter().all(|a| a.position[k] > b.max) {
            return Ok(None);
        }
    }
    for k in 0..2 {
        let b = bounds[k];
        let c = bounds[1 - k];
        if !p
            .iter()
            .all(|a| c.min < a.position[1 - k] && a.position[1 - k] < c.max)
        {
            continue;
        }
        let (start, end) = (p[0].position[k], p[p.len() - 1].position[k]);
        let forward = start == b.min
            && end == b.max
            && p.windows(2).all(|q| q[0].position[k] < q[1].position[k]);
        let reverse = start == b.max
            && end == b.min
            && p.windows(2).all(|q| q[0].position[k] > q[1].position[k]);
        match (k, forward, reverse) {
            (0, true, _) => return Ok(Some(PlaneSeamDirection::UMinToUMax)),
            (0, _, true) => return Ok(Some(PlaneSeamDirection::UMaxToUMin)),
            (1, true, _) => return Ok(Some(PlaneSeamDirection::VMinToVMax)),
            (1, _, true) => return Ok(Some(PlaneSeamDirection::VMaxToVMin)),
            _ => {}
        }
    }
    Err(unsupported(
        "section cannot be certified as a simple opposite-side finite plane trim",
    ))
}

/// Dispatch an analytic/freeform pair without manufacturing a mesh, a
/// surrogate surface, or a fitted marching curve for an unsupported family.
pub fn intersect_nurbs_analytic(
    nurbs: &NurbsSurface,
    support: &Surface3D,
    domain: SurfaceDomain,
) -> Result<Option<MixedPlaneSection>> {
    match support {
        Surface3D::Plane { frame } => intersect_nurbs_plane(nurbs, *frame, domain),
        Surface3D::Cylinder { .. } | Surface3D::Sphere { .. } | Surface3D::Cone { .. } => Err(
            unsupported("curved analytic support has no admitted exact freeform certificate"),
        ),
        _ => Err(unsupported(
            "requires an admitted analytic primitive support",
        )),
    }
}

/// Exact SSI against a complete rectangular plane chart. Both operands
/// must already be expressed in the same physical frame. Returns no
/// intersection only from whole-domain sign or certified chart exclusion.
/// Existing partial/hole trims are a topology-level responsibility.
pub fn intersect_nurbs_plane(
    s: &NurbsSurface,
    plane: Plane,
    domain: SurfaceDomain,
) -> Result<Option<MixedPlaneSection>> {
    intersect_nurbs_plane_impl(s, plane, domain, false)
}

/// Split-only exact affine chart recovery. The input surface geometry is
/// unchanged; only the cut-axis parameter gauge may differ in the receipt.
pub(super) fn intersect_nurbs_plane_for_split(
    s: &NurbsSurface,
    plane: Plane,
    domain: SurfaceDomain,
) -> Result<Option<MixedPlaneSection>> {
    intersect_nurbs_plane_impl(s, plane, domain, true)
}

fn intersect_nurbs_plane_impl(
    s: &NurbsSurface,
    plane: Plane,
    domain: SurfaceDomain,
    allow_chart_change: bool,
) -> Result<Option<MixedPlaneSection>> {
    if !ordered(domain.u) || !ordered(domain.v) {
        return Err(BrepV2Error::InvalidParameter {
            field: "plane domain",
            reason: "expected finite increasing bounds".into(),
        });
    }
    let (u, v) = (s.degree_u, s.degree_v);
    if !(1..=MAX_DEGREE).contains(&u)
        || !(1..=MAX_DEGREE).contains(&v)
        || s.num_u != u + 1
        || s.num_v != v + 1
        || s.control_points.len() != (u + 1) * (v + 1)
    {
        return Err(unsupported("requires a bounded tensor Bézier control net"));
    }
    let authored = [clamped_knots(u, &s.knots_u)?, clamped_knots(v, &s.knots_v)?];
    let chart = Chart::new(plane)?;
    let controls = s
        .control_points
        .iter()
        .copied()
        .map(homogeneous)
        .collect::<Result<Vec<_>>>()?;
    let signed = controls
        .iter()
        .copied()
        .map(|p| chart.signed(p))
        .collect::<Result<Vec<_>>>()?;
    if signed.iter().all(|x| x.sign() == 1) || signed.iter().all(|x| x.sign() == -1) {
        return Ok(None);
    }
    if signed.iter().all(|x| *x == Dy::ZERO) {
        return Err(degenerate(
            "the freeform patch coincides with the analytic plane",
        ));
    }
    let mut selected = None;
    for axis in [IsoAxis::V, IsoAxis::U] {
        let rows = fix_rows(&signed, s.num_u, s.num_v, axis);
        if let Some(sign) = monotone_crossing(&rows)? {
            selected = Some((axis, rows, sign));
            break;
        }
    }
    let Some((axis, rows, sign)) = selected else {
        return Err(degenerate(
            "no strictly transverse full crossing; contact or partial branch",
        ));
    };
    // Keep the existing dyadic certificate first. A linear ratio is
    // needed only if it fails, so cross-products cannot regress an
    // already-certifiable dyadic cut by overflowing the dyadic budget.
    let t = root(&rows, sign);
    let (crossing, other) = match axis {
        IsoAxis::U => (0, 1),
        IsoAxis::V => (1, 0),
    };
    let original_cut = authored[crossing];
    let lo = Dy::read(original_cut.min)?;
    let hi = Dy::read(original_cut.max)?;
    let (in_cut, cut, source_cut_chart, ratio, dyadic) = match t {
        Ok(t) => match blend(lo, hi, t).and_then(Dy::binary64) {
            Ok(cut) => (original_cut, cut, None, None, Some(t)),
            Err(_) if allow_chart_change => {
                // The normalized parameter is representable even if the
                // authored affine image of it is not.
                let chart = ParameterRange { min: 0., max: 1. };
                (chart, t.binary64()?, Some(chart), None, Some(t))
            }
            Err(err) => return Err(err),
        },
        Err(original_error) => {
            if rows[0].len() != 2 {
                return Err(original_error);
            }
            let (n, d) = linear_root(&rows)?;
            let exact = rational_blend(lo, hi, n, d).and_then(Dy::binary64);
            if let Ok(cut) = exact {
                (original_cut, cut, None, Some((n, d)), None)
            } else if allow_chart_change {
                // [-n, d-n] has the exact zero at ratio n/d. In this
                // chart the full spatial patch and all its source curves
                // are unchanged (affine reparameterization only).
                let chart = ParameterRange {
                    min: n.neg()?.binary64()?,
                    max: d.sub(n)?.binary64()?,
                };
                if !ordered(chart) {
                    return Err(precision());
                }
                (chart, 0., Some(chart), Some((n, d)), None)
            } else {
                return Err(precision());
            }
        }
    };
    if !(in_cut.min < cut && cut < in_cut.max) {
        return Err(precision());
    }
    let rows = fix_rows(&controls, s.num_u, s.num_v, axis);
    let mut lo = Vec::new();
    let mut hi = Vec::new();
    let mut seam = Vec::new();
    for row in rows {
        let (l, h, p) = if let Some(t) = dyadic {
            split_row(&row, t)?
        } else if let (Some((n, d)), [a, b]) = (ratio, row.as_slice()) {
            let mut p = [Dy::ZERO; 4];
            for k in 0..4 {
                p[k] = rational_blend(a[k], b[k], n, d)?;
            }
            (vec![*a, p], vec![p, *b], p)
        } else {
            return Err(precision());
        };
        lo.push(l);
        hi.push(h);
        seam.push(p);
    }
    let uv = seam
        .iter()
        .copied()
        .map(|p| chart.project(p))
        .collect::<Result<Vec<_>>>()?;
    let Some(plane_side) = plane_seam(&uv, domain)? else {
        return Ok(None);
    };
    let poles = seam
        .into_iter()
        .map(euclidean)
        .collect::<Result<Vec<_>>>()?;
    let degrees = [u, v];
    let knots = [&s.knots_u, &s.knots_v];
    let d = authored[other];
    let make_piece = |rows: Vec<Vec<H>>, cut_domain: ParameterRange| -> Result<NurbsSurface> {
        let h = if axis == IsoAxis::U {
            transpose(&rows)
        } else {
            rows.into_iter().flatten().collect()
        };
        let points = h.into_iter().map(euclidean).collect::<Result<_>>()?;
        let mut k = [s.knots_u.clone(), s.knots_v.clone()];
        k[crossing] = bezier_knots(degrees[crossing], cut_domain);
        let [ku, kv] = k;
        Ok(NurbsSurface::new(u, v, ku, kv, s.num_u, s.num_v, points)?)
    };
    let moving = |x| match axis {
        IsoAxis::U => [cut, x],
        IsoAxis::V => [x, cut],
    };
    Ok(Some(MixedPlaneSection {
        master: Curve3D::NurbsCurve {
            curve: NurbsCurve::new(degrees[other], knots[other].clone(), poles, false)?,
        },
        nurbs_pcurve: PCurve2D::Line {
            start: moving(d.min),
            end: moving(d.max),
            domain: d,
        },
        plane_pcurve: PCurve2D::NurbsCurve {
            degree: degrees[other],
            knots: knots[other].clone(),
            control_points: uv,
            domain: d,
        },
        nurbs_subpatches: [
            make_piece(
                lo,
                ParameterRange {
                    min: in_cut.min,
                    max: cut,
                },
            )?,
            make_piece(
                hi,
                ParameterRange {
                    min: cut,
                    max: in_cut.max,
                },
            )?,
        ],
        axis,
        cut_parameter: cut,
        source_cut_chart,
        plane_side,
    }))
}

#[cfg(test)]
#[path = "mixed_ssi_tests.rs"]
mod tests;

#[path = "mixed_cylinder_ssi.rs"]
mod cylinder;
pub use cylinder::{intersect_nurbs_cylinder_axial, CardinalGenerator, MixedCylinderSection};

pub use cylinder::finite_panel::split_open_cylinder;

#[path = "mixed_graph_cylinder_section.rs"]
mod graph_cylinder;
pub use graph_cylinder::{
    intersect_bilinear_heightgraph_vertical_cylinder, LiftedCircleQuarter,
    LiftedGraphCylinderSection,
};

#[path = "mixed_graph_level_circle.rs"]
mod level_circle;
pub use level_circle::{certify_level_graph_cone_section, certify_level_graph_cylinder_section, LevelGraphConeSection, LevelGraphCylinderSection};
pub(in crate::brep::v2) use level_circle::{certify_level_support,graph_local_moments,LocalGraphMoments};

pub(in crate::brep::v2) use level_circle::{recover_cone_base,exact_cone_line_subset};
