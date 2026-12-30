//! Certified positive shared Bernstein denominator for a
//! rational NetworkSrf family. No approximating resample, tolerance budget
//! must already be allocated by the caller. Only one full clamped span per
//! curve here; preserving multispan knots is a separate bounded extension.
use crate::brep::v2::BrepV2Error;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;

const MAX_DEGREE: usize = 32; // existing exact elevation limit
type R<T> = Result<T, BrepV2Error>;
fn invalid(reason: &'static str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "network_srf",
        reason: reason.into(),
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    lo: f64,
    hi: f64,
}
impl Bounds {
    fn exact(x: f64) -> Self {
        Self { lo: x, hi: x }
    }
    fn around(lo: f64, hi: f64) -> R<Self> {
        let lo = lo.next_down();
        let hi = hi.next_up();
        if lo.is_finite() && hi.is_finite() {
            Ok(Self { lo, hi })
        } else {
            Err(invalid(
                "The homogeneous polynomial product exceeds binary64 range.",
            ))
        }
    }
    fn add(self, b: Self) -> R<Self> {
        Self::around(self.lo + b.lo, self.hi + b.hi)
    }
    fn subtract(self, b: Self) -> R<Self> {
        Self::around(self.lo - b.hi, self.hi - b.lo)
    }
    fn multiply(self, b: Self) -> R<Self> {
        let x = [
            self.lo * b.lo,
            self.lo * b.hi,
            self.hi * b.lo,
            self.hi * b.hi,
        ];
        Self::around(
            x.into_iter().fold(f64::INFINITY, f64::min),
            x.into_iter().fold(f64::NEG_INFINITY, f64::max),
        )
    }
    fn dividing_by(self, b: f64) -> R<Self> {
        if !b.is_finite() || b <= 0. {
            return Err(invalid("A rational section has a nonpositive denominator."));
        }
        Self::around(self.lo / b, self.hi / b)
    }
    fn abs_max(self) -> f64 {
        self.lo.abs().max(self.hi.abs())
    }
    fn estimate(self) -> f64 {
        self.lo * 0.5 + self.hi * 0.5
    }
}
fn choose(n: usize, k: usize) -> u64 {
    let k = k.min(n - k);
    (1..=k).fold(1, |x, i| x * (n - i + 1) as u64 / i as u64)
}
fn polynomial_product(a: &[Bounds], b: &[Bounds]) -> R<Vec<Bounds>> {
    let (p, q) = (a.len() - 1, b.len() - 1);
    debug_assert!(p + q <= MAX_DEGREE);
    let mut output = Vec::with_capacity(p + q + 1);
    for k in 0..=p + q {
        let mut value = Bounds::exact(0.);
        for i in k.saturating_sub(q)..=p.min(k) {
            let j = k - i;
            // Exactly representable integers at the current degree bound;
            // outward division covers the actual real Bernstein factor.
            let c =
                Bounds::exact((choose(p, i) * choose(q, j)) as f64)
                    .dividing_by(choose(p + q, k) as f64)?;
            value = value.add(c.multiply(a[i])?.multiply(b[j])?)?;
        }
        output.push(value);
    }
    Ok(output)
}

#[derive(Clone)]
struct Homogeneous {
    numerator: [Vec<Bounds>; 3],
    weight: Vec<Bounds>,
}
fn homogeneous(c: &NurbsCurve) -> R<Homogeneous> {
    // A nonzero projective rescaling is mathematically exact. In practice,
    // the division is outward-enclosed, even if authored weights vary over
    // many decades. It prevents harmless common weight scales overflowing.
    let scale = c.control_points.iter().map(|p| p.weight).fold(0., f64::max);
    let mut h = Homogeneous {
        numerator: [vec![], vec![], vec![]],
        weight: vec![],
    };
    for p in &c.control_points {
        let w = Bounds::exact(p.weight).dividing_by(scale)?;
        h.weight.push(w);
        for (axis, x) in [p.pos.x, p.pos.y, p.pos.z].into_iter().enumerate() {
            h.numerator[axis].push(Bounds::exact(x).multiply(w)?);
        }
    }
    Ok(h)
}

/// Replace each original representation by its positive homogeneous
/// product lift. All output knot vectors and stored weights are identical.
/// The actual f64 realization of every lifted rational curve must have a
/// certified full-domain world-distance bound from its original locus.
pub(super) fn lift_single_bezier_family(
    source: &[NurbsCurve],
    minimum_degree: usize,
    budget: f64,
) -> R<Vec<NurbsCurve>> {
    if source.len() < 2 || !budget.is_finite() || budget <= 0. {
        return Err(invalid(
            "The common denominator needs two sections and a positive precision budget.",
        ));
    }
    let mut total = 0;
    for c in source {
        c.validate()?;
        let p = c.degree;
        if c.closed
            || p == 0
            || c.control_points.len() != p + 1
            || c.knots[..=p].iter().any(|&x| x != 0.)
            || c.knots[p + 1..].iter().any(|&x| x != 1.)
        {
            return Err(invalid("The positive product lift needs open single-span sections in one normalized chart."));
        }
        total += p;
        if total > MAX_DEGREE {
            return Err(invalid(
                "The common denominator exceeds the exact elevation degree budget.",
            ));
        }
    }
    let sources = source.iter().map(homogeneous).collect::<R<Vec<_>>>()?;
    let ns = sources.len();
    let unit = vec![Bounds::exact(1.)];
    let mut prefix = vec![unit.clone()];
    for h in &sources {
        prefix.push(polynomial_product(prefix.last().unwrap(), &h.weight)?);
    }
    let mut suffix = vec![unit; ns + 1];
    for i in (0..ns).rev() {
        suffix[i] = polynomial_product(&sources[i].weight, &suffix[i + 1])?;
    }
    // Multiplication by 1 in Bernstein form is an exact degree
    // elevation, still covered by the same realization certificate.
    let final_degree = total.max(minimum_degree);
    if final_degree > MAX_DEGREE {
        return Err(invalid(
            "The common denominator exceeds the exact elevation degree budget.",
        ));
    }
    let padding = vec![Bounds::exact(1.); final_degree - total + 1];
    let exact_w = polynomial_product(&prefix[ns], &padding)?;
    let common = exact_w.iter().map(|w| w.estimate()).collect::<Vec<_>>();
    let min_w = common.iter().copied().fold(f64::INFINITY, f64::min);
    if min_w <= 0. || !min_w.is_finite() {
        return Err(invalid(
            "The shared positive denominator is not representable.",
        ));
    }
    let dw = common
        .iter()
        .zip(&exact_w)
        .try_fold(0f64, |max, (&w, exact)| {
            Ok::<f64, BrepV2Error>(max.max(Bounds::exact(w).subtract(*exact)?.abs_max()))
        })?;
    let knots = [vec![0.; final_degree + 1], vec![1.; final_degree + 1]].concat();
    source
        .iter()
        .zip(&sources)
        .enumerate()
        .map(|(i, (original, h))| {
            let other =
                polynomial_product(&polynomial_product(&prefix[i], &suffix[i + 1])?, &padding)?;
            let lifted = h
                .numerator
                .iter()
                .map(|n| polynomial_product(n, &other))
                .collect::<R<Vec<_>>>()?;
            // Bound |N' - N| and |W' - W| using the convex hull of
            // Bernstein coefficients. |C_original| is bounded by the hull
            // of its positive-weight Euclidean poles. For all t,
            // |C_stored-C_original| <= (dn + dw*pmax)/min(W_stored).
            let pmax = original
                .control_points
                .iter()
                .map(|p| ((p.pos.x.abs() + p.pos.y.abs()).next_up() + p.pos.z.abs()).next_up())
                .fold(0f64, f64::max);
            let mut dn = 0f64;
            let mut cp = Vec::with_capacity(final_degree + 1);
            for (k, &w) in common.iter().enumerate() {
                let x = lifted[0][k].estimate() / w;
                let y = lifted[1][k].estimate() / w;
                let z = lifted[2][k].estimate() / w;
                let pos = tomo_geom::Vec3::new(x, y, z);
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err(invalid(
                        "A lifted homogeneous coefficient has no finite position.",
                    ));
                }
                let err = [x, y, z]
                    .into_iter()
                    .enumerate()
                    .try_fold(0f64, |sum, (axis, cp)| {
                        let raw = Bounds::exact(cp).multiply(Bounds::exact(w))?;
                        let e = raw.subtract(lifted[axis][k])?.abs_max();
                        Ok::<f64, BrepV2Error>((sum + e).next_up())
                    })?;
                dn = dn.max(err);
                cp.push(ControlPoint::new(pos, w));
            }
            let error = ((dn + (dw * pmax).next_up()).next_up() / min_w).next_up();
            if !error.is_finite() || error > budget {
                return Err(invalid(
                    "The product lift could not certify every original section within precision.",
                ));
            }
            Ok(NurbsCurve::new(final_degree, knots.clone(), cp, false)?)
        })
        .collect()
}

/// Absolute world-pole residual of the chosen local coordinate, by
/// error-free TwoSum on the actual authored translation. Positive source
/// weights bound the full physical trace by the maximum such residual.
pub(super) fn anchor_rounding_loss(point: Vec3, anchor: Vec3, relative: Vec3) -> f64 {
    fn residual(a: f64, b: f64, x: f64) -> f64 {
        let z = x - a;
        let e = (a - (x - z)) + (-b - z);
        if e.is_finite() {
            e.abs()
        } else {
            f64::INFINITY
        }
    }
    let x = residual(point.x, anchor.x, relative.x);
    let y = residual(point.y, anchor.y, relative.y);
    let z = residual(point.z, anchor.z, relative.z);
    ((x + y).next_up() + z).next_up()
}

fn positive_gauge(x: f64) -> R<f64> {
    if x.is_finite() && x > 0. {
        Ok(x)
    } else {
        Err(invalid(
            "The isoparametric section has no representable positive homogeneous gauge.",
        ))
    }
}

fn unit_span(knots: &[f64], degree: usize, n: usize) -> bool {
    degree <= MAX_DEGREE
        && n == degree + 1
        && knots.len() == n + degree + 1
        && knots[..n].iter().all(|&v| v == 0.)
        && knots[n..].iter().all(|&v| v == 1.)
}

/// Outward de Casteljau of the actual stored output tensor, then a
/// full-interval quotient bound against one physically certified lift.
/// The same along-axis Bézier degree and chart are required. If this and
/// the lift consume disjoint sub-budgets, the total source deviation is
/// bounded by their sum; no checking only the intersections or display.
pub(super) fn certify_single_span_iso(
    surface: &NurbsSurface,
    along_u: bool,
    t: f64,
    lifted: &NurbsCurve,
    budget: f64,
) -> R<f64> {
    if !(0. ..=1.).contains(&t)
        || !budget.is_finite()
        || budget <= 0.
        || !unit_span(&surface.knots_u, surface.degree_u, surface.num_u)
        || !unit_span(&surface.knots_v, surface.degree_v, surface.num_v)
        || surface.num_u.checked_mul(surface.num_v) != Some(surface.control_points.len())
    {
        return Err(invalid(
            "The isoparametric certificate requires a normalized single-span chart.",
        ));
    }
    let (n, k) = if along_u {
        (surface.num_u, surface.num_v)
    } else {
        (surface.num_v, surface.num_u)
    };
    if !unit_span(&lifted.knots, lifted.degree, lifted.control_points.len())
        || lifted.control_points.len() != n
    {
        return Err(invalid(
            "The isoparametric section and the lifted curve do not share one basis.",
        ));
    }
    let t = Bounds::exact(t);
    let mt = Bounds::exact(1.).subtract(t)?;
    fn hom(p: ControlPoint) -> R<[Bounds; 4]> {
        let w = Bounds::exact(positive_gauge(p.weight)?);
        Ok([
            Bounds::exact(p.pos.x).multiply(w)?,
            Bounds::exact(p.pos.y).multiply(w)?,
            Bounds::exact(p.pos.z).multiply(w)?,
            w,
        ])
    }
    let mut actual = Vec::with_capacity(n);
    for i in 0..n {
        let mut row = (0..k)
            .map(|j| {
                hom(surface.control_points[if along_u {
                    i * surface.num_v + j
                } else {
                    j * surface.num_v + i
                }])
            })
            .collect::<R<Vec<_>>>()?;
        for last in (1..k).rev() {
            for j in 0..last {
                for d in 0..4 {
                    row[j][d] = mt.multiply(row[j][d])?.add(t.multiply(row[j + 1][d])?)?;
                }
            }
        }
        actual.push(row[0]);
    }
    let scale = Bounds::exact(positive_gauge(
        actual[0][3].estimate() / lifted.control_points[0].weight,
    )?);
    let mut pmax = 0f64;
    let mut dn = 0f64;
    let mut dw = 0f64;
    let mut wmin = f64::INFINITY;
    for (partial, p) in actual
        .into_iter()
        .zip(lifted.control_points.iter().copied())
    {
        let reference = hom(p)?;
        let mut e = 0f64;
        for d in 0..3 {
            let diff = partial[d]
                .subtract(scale.multiply(reference[d])?)?
                .abs_max();
            e = (e + diff).next_up();
        }
        pmax = pmax.max(((p.pos.x.abs() + p.pos.y.abs()).next_up() + p.pos.z.abs()).next_up());
        dn = dn.max(e);
        dw = dw.max(
            partial[3]
                .subtract(scale.multiply(reference[3])?)?
                .abs_max(),
        );
        wmin = wmin.min(partial[3].lo);
    }
    let wmin = positive_gauge(wmin)?;
    let error = ((dn + (dw * pmax).next_up()).next_up() / wmin).next_up();
    if !error.is_finite() || error > budget {
        return Err(invalid(
            "The stored surface cannot certify this entire rational section within precision.",
        ));
    }
    Ok(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Vec3;

    #[test]
    fn common_positive_lift_preserves_nonproportional_rational_sections() {
        let family: Vec<_> = [0., 0.375, 1.]
            .into_iter()
            .map(|v| {
                let a = 1. + v / 4.;
                let b = 1. / 8. + v / 16.;
                let w = [a, a + b / 2., a + b];
                // x(t)=7t+.25v, y(t)=5v, z(t)=2+.5t²+(.375v)t-.625v²
                // with graph height z/W. Exact degree-2 Bernstein numerators.
                let n0 = 2. - 0.625 * v * v;
                let xn = [
                    v / 4. * a,
                    (v / 4. * (a + b) + a * (7. + v / 4.)) / 2.,
                    (7. + v / 4.) * (a + b),
                ];
                let zn = [n0, n0 + 0.375 * v / 2., n0 + 0.375 * v + 0.5];
                let cp = (0..3)
                    .map(|i| ControlPoint::new(Vec3::new(xn[i] / w[i], 5. * v, zn[i] / w[i]), w[i]))
                    .collect();
                NurbsCurve::new(2, vec![0., 0., 0., 1., 1., 1.], cp, false).unwrap()
            })
            .collect();
        let mut represented = lift_single_bezier_family(&family, 6, 1e-10).unwrap();
        assert!(represented.iter().all(|c| c.degree == 6));
        let weights: Vec<_> = represented[0]
            .control_points
            .iter()
            .map(|p| p.weight)
            .collect();
        for (c, v) in represented.drain(..).zip([0., 0.375, 1.]) {
            assert!(c
                .control_points
                .iter()
                .zip(&weights)
                .all(|(p, &w)| p.weight == w && w > 0.));
            for i in 0..=128 {
                let t = i as f64 / 128.;
                let a = 1. + v / 4. + t / 8. + t * v / 16.;
                let z = (2. + 0.5 * t * t + 0.375 * v * t - 0.625 * v * v) / a;
                assert!(
                    c.evaluate(t)
                        .distance(Vec3::new(7. * t + v / 4., 5. * v, z))
                        < 1e-10
                );
            }
        }
    }

    #[test]
    fn outward_stored_tensor_certificate_checks_full_rational_traces() {
        let rows: Vec<_> = [0., 0.5, 1.]
            .into_iter()
            .map(|v| {
                NurbsCurve::new(
                    1,
                    vec![0., 0., 1., 1.],
                    vec![
                        ControlPoint::new(Vec3::new(0., v, 1.), 1. + v / 4.),
                        ControlPoint::new(Vec3::new(4., v, 1. + v), 1.125 + 3. * v / 8.),
                    ],
                    false,
                )
                .unwrap()
            })
            .collect();
        let lifted = lift_single_bezier_family(&rows, 3, 1e-10).unwrap();
        let mut cp = vec![];
        for i in 0..4 {
            let [a, m, b] = [0, 1, 2].map(|j| lifted[j].control_points[i]);
            assert_eq!(a.weight, m.weight);
            assert_eq!(a.weight, b.weight);
            cp.extend([
                a,
                ControlPoint::new(m.pos * 2. - (a.pos + b.pos) * 0.5, m.weight),
                b,
            ]);
        }
        let mut s = NurbsSurface::new(
            3,
            2,
            lifted[0].knots.clone(),
            vec![0., 0., 0., 1., 1., 1.],
            4,
            3,
            cp,
        )
        .unwrap();
        for (i, t) in [0., 0.5, 1.].into_iter().enumerate() {
            assert!(certify_single_span_iso(&s, true, t, &lifted[i], 1e-10).unwrap() < 1e-10);
        }
        // Vertices/end samples and other sections can still be coincident.
        // A change in an interior along-curve pole must fail the full trace.
        s.control_points[4].pos.z += 0.0001;
        assert!(certify_single_span_iso(&s, true, 0.5, &lifted[1], 1e-10).is_err());
    }

    #[test]
    fn native_network_keeps_all_six_compatible_nonseparable_rational_sections() {
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
            session::KernelSessionV2,
            validate::validate,
            ShellKind, Surface3D,
        };
        let case: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../corpus/failures/kernel/network-compatible-nonseparable.json"
        ))
        .unwrap();
        let (last, setup) = case["commands"].as_array().unwrap().split_last().unwrap();
        let mut session = KernelSessionV2::new("positive-product-network").unwrap();
        for input in setup {
            session
                .execute(serde_json::from_value(input.clone()).unwrap())
                .unwrap();
        }
        let before = session.export_checkpoint_json().unwrap();
        let revision = session.revision();
        let edit = Box::new(serde_json::from_value::<Cmd>(last.clone()).unwrap());
        let KernelOutputV2::Preview { lease, .. } = session
            .execute(Cmd::Preview {
                owner: "positive-product-trace".into(),
                base_revision: revision,
                edit,
            })
            .unwrap()
            .output
        else {
            panic!("missing native network preview")
        };
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        let id = EntityIdV2("out_1".into());
        let body = session
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        validate(&body, 1e-9).unwrap();
        assert_eq!(body.shells[0].kind, ShellKind::Open);
        assert_eq!(
            (body.faces.len(), body.edges.len(), body.vertices.len()),
            (1, 4, 4)
        );
        let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
            panic!("missing rational tensor")
        };
        assert_eq!((surface.degree_u, surface.degree_v), (6, 6));
        assert!(surface.control_points.iter().all(|p| p.weight > 0.));
        let origin = Vec3::new(3500.375, -2180.125, 42.625);
        let at =
            |u: f64, v: f64| body.placement.world_point(surface.evaluate(u, v)).unwrap() - origin;
        let chart = |p: Vec3| {
            (
                (5. * p.x - 0.25 * p.y) / (35. - 0.25 * 0.125),
                (7. * p.y - 0.125 * p.x) / (35. - 0.25 * 0.125),
            )
        };
        let (cu, cv) = chart(at(0., 0.));
        let (du, _) = chart(at(1., 0.));
        let (_, dv) = chart(at(0., 1.));
        assert!((du - cu).abs() > 0.99 && (dv - cv).abs() > 0.99);
        let expected = |u: f64, v: f64| {
            let q = 1. + u / 8. + v / 4. + u * v / 16.;
            let z = (2. + u * u / 2. - 0.625 * v * v + 0.375 * u * v) / q;
            Vec3::new(7. * u + 0.25 * v, 5. * v + 0.125 * u, z)
        };
        let mut n = 0;
        for station in [0., 0.375, 1.] {
            for i in 0..=64 {
                let t = i as f64 / 64.;
                for (u, v) in [(station, t), (t, station)] {
                    let p = at(
                        if du > cu { u } else { 1. - u },
                        if dv > cv { v } else { 1. - v },
                    );
                    assert!(p.distance(expected(u, v)) < 2e-9, "source trace ({u},{v})");
                    n += 1;
                }
            }
        }
        assert_eq!(n, 390);
        assert_eq!(
            session
                .execute(Cmd::CommitPreview { lease })
                .unwrap()
                .revision,
            revision + 1
        );
        let cold = KernelSessionV2::import_checkpoint_json(
            "product-network-cold",
            &session.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        assert_eq!(&body, cold.body(&id).unwrap());
    }
}
