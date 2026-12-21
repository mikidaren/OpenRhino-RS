//! Bounded exact pick classification and line/rational-curve intersections.
//! No sampled curve, angle fitting, or nearest-point guess.
use super::session_curve_edit::{KernelExtendEndV2, KernelExtendModeV2};
use super::*;
use crate::brep::v2::{
    curve_2d::{
        split_extend::{extend_to_cutters_2d, split_by_cutters_2d, SplitPiece2D},
        trim_curve_2d, Curve2D, ExactCurve2D, NurbsCurve2D,
    },
    projection::Dyadic,
    PCurve2D,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const MAX_CUTTERS: usize = 64;
const MAX_ROOT_WORK: usize = 4096;
const MAX_DEPTH: usize = 20;

fn refuse(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "pick curve trim/split/extend",
        reason: reason.into(),
    }
    .into()
}
fn d(x: f64) -> Result<Dyadic> {
    Ok(Dyadic::from_f64(x)?)
}
fn add(a: f64, b: f64) -> Result<f64> {
    Ok(d(a)?.add(d(b)?)?.to_f64()?)
}

fn lin(a: f64, b: f64, t: f64) -> Result<f64> {
    Ok(d(a)?.add(d(b)?.sub(d(a)?)?.mul(d(t)?)?)?.to_f64()?)
}
fn delta(a: [f64; 2], b: [f64; 2]) -> Result<[Dyadic; 2]> {
    Ok([d(a[0])?.sub(d(b[0])?)?, d(a[1])?.sub(d(b[1])?)?])
}
fn cross(a: [Dyadic; 2], b: [Dyadic; 2]) -> Result<Dyadic> {
    Ok(a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?)
}
fn line(c: &ExactCurve2D) -> Result<([f64; 2], [f64; 2])> {
    if let ExactCurve2D::Primitive(Curve2D::Line { start, end }) = c {
        if start == end || !start.iter().chain(end).all(|v| v.is_finite()) {
            return Err(refuse("degenerate line"));
        }
        Ok((*start, *end))
    } else {
        Err(refuse("mixed NURBS intersection requires a native line"))
    }
}
fn param(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> Result<f64> {
    let v = delta(b, a)?;
    let z = delta(p, a)?;
    if cross(v, z)?.significand != 0 {
        return Err(refuse("pick or crossing not exactly on line"));
    }
    let k = usize::from(v[0].significand == 0);
    Ok(z[k].div_exact(v[k])?.to_f64()?)
}
/// Finite cutter membership without requiring its parameter to fit f64.
fn finite_line(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> Result<bool> {
    if cross(delta(b, a)?, delta(p, a)?)?.significand != 0 {
        return Err(refuse("line crossing support mismatch"));
    }
    if p == a || p == b {
        return Err(refuse("cutter endpoint contact"));
    }
    Ok((0..2).all(|i| p[i] >= a[i].min(b[i]) && p[i] <= a[i].max(b[i])))
}
fn bounds(c: &NurbsCurve2D) -> Result<(usize, &[crate::brep::v2::WeightedUv], f64, f64)> {
    let PCurve2D::NurbsCurve {
        degree,
        control_points,
        domain,
        ..
    } = c.as_pcurve()
    else {
        return Err(refuse("not a NURBS"));
    };
    if !(1..=3).contains(degree) || control_points.len() != degree + 1 {
        return Err(refuse(
            "NURBS crossing requires one clamped positive-weight Bezier span of degree 1..3",
        ));
    }
    Ok((*degree, control_points, domain.min, domain.max))
}
/// Positive denominator: sign of the rational curve's line equation is
/// sign of its homogeneous Bernstein numerator.
fn coefficients(c: &NurbsCurve2D, a: [f64; 2], b: [f64; 2]) -> Result<Vec<Dyadic>> {
    let (_, p, _, _) = bounds(c)?;
    let v = delta(b, a)?;
    if v.iter().all(|q| q.significand == 0) {
        return Err(refuse("zero cutter direction"));
    }
    p.iter()
        .map(|p| Ok(cross(v, delta(p.position, a)?)?.mul(d(p.weight)?)?))
        .collect()
}
fn half(a: Dyadic, b: Dyadic) -> Result<Dyadic> {
    Ok(a.add(b)?.mul(d(0.5)?)?)
}
fn subdivision(c: &[Dyadic]) -> Result<(Vec<Dyadic>, Vec<Dyadic>)> {
    let n = c.len();
    let mut row = c.to_vec();
    let mut l = vec![row[0]];
    let mut r = vec![row[n - 1]];
    for k in (1..n).rev() {
        for j in 0..k {
            row[j] = half(row[j], row[j + 1])?;
        }
        l.push(row[0]);
        r.push(row[k - 1]);
    }
    r.reverse();
    Ok((l, r))
}
fn isolate(
    c: &[Dyadic],
    a: f64,
    b: f64,
    depth: usize,
    work: &mut usize,
    roots: &mut Vec<f64>,
) -> Result<()> {
    *work += 1;
    if *work > MAX_ROOT_WORK {
        return Err(refuse("NURBS root isolation budget exceeded"));
    }
    let pos = c.iter().any(|q| q.significand > 0);
    let neg = c.iter().any(|q| q.significand < 0);
    if !pos && !neg {
        return Err(refuse("coincident NURBS line support"));
    }
    // Bernstein bases strictly positive inside every span. Endpoint zeros
    // already owned by the parent; same-sign nonzero coefficients certify
    // no other interior roots.
    if !(pos && neg) {
        return Ok(());
    }
    if depth >= MAX_DEPTH {
        return Err(refuse(
            "NURBS root not certified at bounded dyadic parameter",
        ));
    }
    let mid = lin(a, b, 0.5)?;
    let (l, r) = subdivision(c)?;
    if l.last().unwrap().significand == 0 {
        let n = l.len();
        // derivative of restricted Bernstein numerator at right endpoint.
        // Nonzero derivative proves a transverse crossing.
        if l[n - 2].significand == 0 {
            return Err(refuse("tangent or repeated NURBS root"));
        }
        roots.push(mid);
    }
    isolate(&l, a, mid, depth + 1, work, roots)?;
    isolate(&r, mid, b, depth + 1, work, roots)
}
fn root_parameters(
    c: &NurbsCurve2D,
    a: [f64; 2],
    b: [f64; 2],
    work: &mut usize,
) -> Result<Vec<f64>> {
    let coeff = coefficients(c, a, b)?;
    if coeff[0].significand == 0 || coeff.last().unwrap().significand == 0 {
        return Err(refuse("NURBS endpoint contact"));
    }
    let mut roots = vec![];
    isolate(&coeff, 0., 1., 0, work, &mut roots)?;
    roots.sort_by(f64::total_cmp);
    roots.dedup();
    let (_, _, lo, hi) = bounds(c)?;
    roots.into_iter().map(|t| lin(lo, hi, t)).collect()
}
fn point_at(c: &NurbsCurve2D, t: f64) -> Result<[f64; 2]> {
    let (n, p, lo, hi) = bounds(c)?;
    let q = d(t)?.sub(d(lo)?)?.div_exact(d(hi)?.sub(d(lo)?)?)?;
    let one = d(1.)?.sub(q)?;
    let mut row = p
        .iter()
        .map(|p| {
            let w = d(p.weight)?;
            Ok([d(p.position[0])?.mul(w)?, d(p.position[1])?.mul(w)?, w])
        })
        .collect::<Result<Vec<_>>>()?;
    for k in (1..=n).rev() {
        for i in 0..k {
            for j in 0..3 {
                row[i][j] = row[i][j].mul(one)?.add(row[i + 1][j].mul(q)?)?;
            }
        }
    }
    Ok([
        row[0][0].div_exact(row[0][2])?.to_f64()?,
        row[0][1].div_exact(row[0][2])?.to_f64()?,
    ])
}
fn line_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], e: [f64; 2]) -> Result<Option<[f64; 2]>> {
    let v = delta(b, a)?;
    let w = delta(e, c)?;
    let z = delta(c, a)?;
    let den = cross(v, w)?;
    if den.significand == 0 {
        if cross(v, z)?.significand == 0 {
            return Err(refuse("collinear cutter support"));
        }
        return Ok(None);
    }
    let num = cross(z, w)?;
    Ok(Some([
        d(a[0])?.add(v[0].mul(num)?.div_exact(den)?)?.to_f64()?,
        d(a[1])?.add(v[1].mul(num)?.div_exact(den)?)?.to_f64()?,
    ]))
}
#[derive(Clone)]
struct Piece {
    from: f64,
    to: f64,
    curves: Vec<ExactCurve2D>,
}
impl From<SplitPiece2D> for Piece {
    fn from(p: SplitPiece2D) -> Self {
        Self {
            from: p.from,
            to: p.to,
            curves: p.curves.into_iter().map(Into::into).collect(),
        }
    }
}
fn piecewise(target: &ExactCurve2D, cutters: &[ExactCurve2D]) -> Result<Vec<Piece>> {
    if cutters.is_empty() || cutters.len() > MAX_CUTTERS {
        return Err(refuse("requires 1..64 cutters"));
    }
    if matches!(target, ExactCurve2D::Primitive(_))
        && cutters
            .iter()
            .all(|c| matches!(c, ExactCurve2D::Primitive(_)))
    {
        return Ok(split_by_cutters_2d(target, cutters)?
            .into_iter()
            .map(Into::into)
            .collect());
    }
    let mut parameters = vec![];
    let mut work = 0;
    let (lo, hi) = match target {
        ExactCurve2D::Nurbs(n) => {
            let (_, _, lo, hi) = bounds(n)?;
            for c in cutters {
                let (a, b) = line(c)?;
                for t in root_parameters(n, a, b, &mut work)? {
                    let p = point_at(n, t)?;
                    if finite_line(a, b, p)? {
                        parameters.push(t);
                    }
                }
            }
            (lo, hi)
        }
        ExactCurve2D::Primitive(Curve2D::Line { .. }) => {
            let (a, b) = line(target)?;
            for c in cutters {
                match c {
                    ExactCurve2D::Nurbs(n) => {
                        for t in root_parameters(n, a, b, &mut work)? {
                            let p = point_at(n, t)?;
                            let t = param(a, b, p)?;
                            if t == 0. || t == 1. {
                                return Err(refuse("target endpoint contact"));
                            }
                            if 0. < t && t < 1. {
                                parameters.push(t);
                            }
                        }
                    }
                    _ => {
                        let (c, e) = line(c)?;
                        if let Some(p) = line_cross(a, b, c, e)? {
                            if finite_line(c, e, p)? {
                                let t = param(a, b, p)?;
                                if t == 0. || t == 1. {
                                    return Err(refuse("target endpoint contact"));
                                }
                                if 0. < t && t < 1. {
                                    parameters.push(t);
                                }
                            }
                        }
                    }
                }
            }
            (0., 1.)
        }
        _ => return Err(refuse("NURBS crossing with circle or arc is not certified")),
    };
    parameters.sort_by(f64::total_cmp);
    parameters.dedup();
    if parameters.is_empty() {
        return Err(refuse("no interior intersection"));
    }
    parameters.insert(0, lo);
    parameters.push(hi);
    parameters
        .windows(2)
        .map(|w| {
            let c = match target {
                ExactCurve2D::Nurbs(n) => n.trim(w[0], w[1])?.into(),
                ExactCurve2D::Primitive(p) => trim_curve_2d(*p, w[0], w[1])?.into(),
            };
            Ok(Piece {
                from: w[0],
                to: w[1],
                curves: vec![c],
            })
        })
        .collect()
}

pub(super) fn split_pick_curves(
    target: &ExactCurve2D,
    cutters: &[ExactCurve2D],
) -> Result<Vec<ExactCurve2D>> {
    Ok(piecewise(target, cutters)?
        .into_iter()
        .flat_map(|p| p.curves)
        .collect())
}

/// Symbolic cardinal tokens, including a wrapped circle interval. Angular
/// click rays are compared by octant; no atan2 or rounded angle inversion.
fn angular_key(t: f64) -> Result<i32> {
    for (i, x) in [0., FRAC_PI_2, PI, 3. * FRAC_PI_2, TAU]
        .into_iter()
        .enumerate()
    {
        if t == x {
            return Ok((2 * i) as i32);
        }
        if i < 4 && i > 0 && add(x, TAU).ok() == Some(t) {
            return Ok(8 + (2 * i) as i32);
        }
    }
    Err(refuse(
        "click classification requires cardinal angular interval bounds",
    ))
}
fn ray_key(p: [f64; 2], c: [f64; 2], r: f64) -> Result<i32> {
    let q = delta(p, c)?;
    if q[0]
        .mul(q[0])?
        .add(q[1].mul(q[1])?)?
        .sub(d(r)?.mul(d(r)?)?)?
        .significand
        != 0
    {
        return Err(refuse("circular pick needs an exact on-support point"));
    }
    let (x, y) = (q[0].significand.signum(), q[1].significand.signum());
    Ok(match (x, y) {
        (1, 0) => 0,
        (1, 1) => 1,
        (0, 1) => 2,
        (-1, 1) => 3,
        (-1, 0) => 4,
        (-1, -1) => 5,
        (0, -1) => 6,
        (1, -1) => 7,
        _ => return Err(refuse("ambiguous circular pick")),
    })
}
fn nurbs_point_parameter(n: &NurbsCurve2D, p: [f64; 2]) -> Result<f64> {
    // An exact witness may be tangent to one coordinate support. A second
    // support can independently prove the complete preimage; no sampling.
    let mut work = 0;
    for k in 0..2 {
        let attempt = (|| -> Result<Vec<f64>> {
            let mut q = p;
            q[k] = add(q[k], 1.)?;
            let roots = root_parameters(n, p, q, &mut work)?;
            let mut params = vec![];
            for t in roots {
                if point_at(n, t)? == p {
                    params.push(t);
                }
            }
            Ok(params)
        })();
        if let Ok(params) = attempt {
            let [t] = params.as_slice() else {
                return Err(refuse(
                    "NURBS pick is not an unambiguous exact interior point",
                ));
            };
            return Ok(*t);
        }
    }
    Err(refuse("NURBS pick preimage could not be certified"))
}
pub(super) fn trim_pick_curves(
    target: &ExactCurve2D,
    cutters: &[ExactCurve2D],
    picks: &[[f64; 2]],
    keep: bool,
) -> Result<Vec<ExactCurve2D>> {
    if picks.is_empty() || picks.len() > MAX_CUTTERS {
        return Err(refuse("requires 1..64 picks"));
    }
    let pieces = piecewise(target, cutters)?;
    let mut selected = BTreeSet::new();
    for p in picks {
        let mut hit = vec![];
        match target {
            ExactCurve2D::Primitive(
                Curve2D::Circle { center, radius, .. } | Curve2D::Arc { center, radius, .. },
            ) => {
                let k = ray_key(*p, *center, *radius)?;
                for (i, piece) in pieces.iter().enumerate() {
                    let (a, b) = (angular_key(piece.from)?, angular_key(piece.to)?);
                    // The source seam is not a boundary when a piece wraps.
                    let q = if k < a && b >= 8 { k + 8 } else { k };
                    if q == a || q == b {
                        return Err(refuse("pick on cut or source endpoint"));
                    }
                    if a < q && q < b {
                        hit.push(i);
                    }
                }
            }
            _ => {
                let t = match target {
                    ExactCurve2D::Nurbs(n) => nurbs_point_parameter(n, *p)?,
                    _ => {
                        let (a, b) = line(target)?;
                        param(a, b, *p)?
                    }
                };
                for (i, piece) in pieces.iter().enumerate() {
                    if t == piece.from || t == piece.to {
                        return Err(refuse("pick on cut or source endpoint"));
                    }
                    if piece.from < t && t < piece.to {
                        hit.push(i);
                    }
                }
            }
        }
        let [i] = hit.as_slice() else {
            return Err(refuse("pick not on unique retained support interval"));
        };
        if !selected.insert(*i) {
            return Err(refuse("duplicate pick interval"));
        }
    }
    let out = pieces
        .into_iter()
        .enumerate()
        .filter(|(i, _)| selected.contains(i) == keep)
        .flat_map(|(_, p)| p.curves)
        .collect::<Vec<_>>();
    if out.is_empty() {
        return Err(refuse("trim would remove every interval"));
    }
    Ok(out)
}

pub(super) fn extend_pick_curve(
    target: &ExactCurve2D,
    cutters: &[ExactCurve2D],
    end: KernelExtendEndV2,
    mode: KernelExtendModeV2,
) -> Result<ExactCurve2D> {
    if cutters.is_empty() || cutters.len() > MAX_CUTTERS {
        return Err(refuse("requires 1..64 cutters"));
    }
    if cutters
        .iter()
        .all(|c| matches!(c, ExactCurve2D::Primitive(_)))
    {
        return Ok(extend_to_cutters_2d(target, end.into(), mode.into(), cutters)?.into());
    }
    if matches!(mode, KernelExtendModeV2::Arc) {
        return Err(refuse("line extension needs line or smooth mode"));
    }
    let (a, b) = line(target)?;
    let mut best: Option<(f64, [f64; 2])> = None;
    let mut work = 0;
    let start = matches!(end, KernelExtendEndV2::Start);
    let mut consider = |p: [f64; 2]| -> Result<()> {
        let t = param(a, b, p)?;
        if (start && t < 0. || !start && t > 1.)
            && best.is_none_or(|(u, _)| if start { t > u } else { t < u })
        {
            best = Some((t, p));
        }
        Ok(())
    };
    for c in cutters {
        match c {
            ExactCurve2D::Nurbs(n) => {
                for t in root_parameters(n, a, b, &mut work)? {
                    consider(point_at(n, t)?)?;
                }
            }
            _ => {
                let (c, e) = line(c)?;
                if let Some(p) = line_cross(a, b, c, e)? {
                    if finite_line(c, e, p)? {
                        consider(p)?;
                    }
                }
            }
        }
    }
    let (_, p) = best.ok_or_else(|| refuse("no eligible forward boundary"))?;
    Ok(Curve2D::Line {
        start: if start { p } else { a },
        end: if start { b } else { p },
    }
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{curve_2d::CurveSense2D, ParameterRange, WeightedUv};
    fn l(a: [f64; 2], b: [f64; 2]) -> ExactCurve2D {
        Curve2D::Line { start: a, end: b }.into()
    }
    fn roof() -> ExactCurve2D {
        ExactCurve2D::try_from(PCurve2D::NurbsCurve {
            degree: 2,
            knots: vec![0., 0., 0., 1., 1., 1.],
            control_points: [[0., 0.], [2., 4.], [4., 0.]]
                .into_iter()
                .map(|position| WeightedUv {
                    position,
                    weight: 1.,
                })
                .collect(),
            domain: ParameterRange { min: 0., max: 1. },
        })
        .unwrap()
    }
    #[test]
    fn pick_trim_line_multiple_keep_discard_and_ambiguity() {
        let t = l([0., 0.], [8., 0.]);
        let c = [l([6., -2.], [6., 2.]), l([2., -2.], [2., 2.])];
        let p = split_pick_curves(&t, &c).unwrap();
        assert_eq!(
            p,
            vec![
                l([0., 0.], [2., 0.]),
                l([2., 0.], [6., 0.]),
                l([6., 0.], [8., 0.])
            ]
        );
        assert_eq!(
            trim_pick_curves(&t, &c, &[[4., 0.]], false).unwrap(),
            vec![p[0].clone(), p[2].clone()]
        );
        assert_eq!(
            trim_pick_curves(&t, &c, &[[1., 0.], [7., 0.]], true).unwrap(),
            vec![p[0].clone(), p[2].clone()]
        );
        assert!(trim_pick_curves(&t, &c, &[[2., 0.]], false).is_err());
        assert!(trim_pick_curves(&t, &c, &[[4., 0.125]], false).is_err());
        assert!(trim_pick_curves(&t, &c, &[[3., 0.], [4., 0.]], false).is_err());
        assert!(trim_pick_curves(&t, &c, &[[1., 0.], [4., 0.], [7., 0.]], false).is_err());
    }
    #[test]
    fn pick_trim_exact_noncardinal_circle_click() {
        let t = Curve2D::Circle {
            center: [0., 0.],
            radius: 5.,
            sense: CurveSense2D::Forward,
        }
        .into();
        let c = [l([-6., 0.], [6., 0.]), l([0., -6.], [0., 6.])];
        let p = split_pick_curves(&t, &c).unwrap();
        assert_eq!(p.len(), 4);
        let q = trim_pick_curves(&t, &c, &[[3., 4.]], true).unwrap();
        assert_eq!(q, vec![p[0].clone()]);
        assert!(trim_pick_curves(&t, &c, &[[5., 0.]], true).is_err());
        assert!(trim_pick_curves(&t, &c, &[[3., 3.]], true).is_err());
        let r = Curve2D::Circle {
            center: [0., 0.],
            radius: 5.,
            sense: CurveSense2D::Reversed,
        }
        .into();
        let q = trim_pick_curves(&r, &c, &[[3., 4.]], true).unwrap();
        assert_eq!(
            q,
            vec![Curve2D::Arc {
                center: [0., 0.],
                radius: 5.,
                min: 0.,
                max: FRAC_PI_2,
                sense: CurveSense2D::Reversed
            }
            .into()]
        );
    }
    #[test]
    fn pick_trim_nurbs_exact_two_roots_and_reverse_cutter() {
        let n = roof();
        let cutter = l([-1., 1.5], [5., 1.5]);
        let p = split_pick_curves(&n, &[cutter.clone()]).unwrap();
        assert_eq!(p.len(), 3);
        let ExactCurve2D::Nurbs(mid) = &p[1] else {
            panic!("exact rational middle span")
        };
        assert_eq!(
            mid.domain(),
            ParameterRange {
                min: 0.25,
                max: 0.75
            }
        );
        assert_eq!(point_at(mid, 0.25).unwrap(), [1., 1.5]);
        assert_eq!(point_at(mid, 0.75).unwrap(), [3., 1.5]);
        assert_eq!(
            trim_pick_curves(&n, &[cutter.clone()], &[[2., 2.]], true).unwrap(),
            vec![p[1].clone()]
        );
        assert_eq!(
            trim_pick_curves(&n, &[cutter.clone()], &[[2., 2.]], false).unwrap(),
            vec![p[0].clone(), p[2].clone()]
        );
        // Target line of length 6 has non-dyadic split parameters; refuse.
        assert!(split_pick_curves(&cutter, &[n.clone()]).is_err());
        let q = split_pick_curves(&l([0., 1.5], [4., 1.5]), &[n.clone()]).unwrap();
        assert_eq!(
            q,
            vec![
                l([0., 1.5], [1., 1.5]),
                l([1., 1.5], [3., 1.5]),
                l([3., 1.5], [4., 1.5])
            ]
        );
    }
    #[test]
    fn pick_trim_nurbs_tangent_irrational_and_extend() {
        let n = roof();
        assert!(split_pick_curves(&n, &[l([-1., 2.], [5., 2.])]).is_err());
        assert!(split_pick_curves(&n, &[l([-1., 1.], [5., 1.])]).is_err());
        assert!(split_pick_curves(&n, &[l([1., 1.5], [5., 1.5])]).is_err());
        let t = l([0., 1.5], [0.5, 1.5]);
        assert_eq!(
            extend_pick_curve(&t, &[n], KernelExtendEndV2::End, KernelExtendModeV2::Line).unwrap(),
            l([0., 1.5], [1., 1.5])
        );
    }
}
