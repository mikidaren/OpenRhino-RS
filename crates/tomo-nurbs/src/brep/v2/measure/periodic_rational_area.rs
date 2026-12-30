//! Certified open-sheet area for a finite rational quadrant rim.
//! Bound the actual homogeneous Bézier spans; the encoded positive weight
//! is never replaced by the irrational quarter-circle value.
use crate::brep::v2::{
    boolean::periodic_strip_cut::verify_planar_product, measure::AreaBounds, BrepBodyV2,
    BrepV2Error,
};

type R<T> = Result<T, BrepV2Error>;
fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "periodic rational sheet area",
        reason: reason.into(),
    }
}

#[derive(Clone, Copy, Debug)]
struct Interval {
    lo: f64,
    hi: f64,
}
impl Interval {
    fn exact(x: f64) -> Self {
        Self { lo: x, hi: x }
    }
    fn width(self) -> f64 {
        (self.hi - self.lo).next_up()
    }
    fn add(self, b: Self) -> Self {
        Self {
            lo: (self.lo + b.lo).next_down(),
            hi: (self.hi + b.hi).next_up(),
        }
    }
    fn sub(self, b: Self) -> Self {
        Self {
            lo: (self.lo - b.hi).next_down(),
            hi: (self.hi - b.lo).next_up(),
        }
    }
    fn mul(self, b: Self) -> Self {
        let q = [
            self.lo * b.lo,
            self.lo * b.hi,
            self.hi * b.lo,
            self.hi * b.hi,
        ];
        Self {
            lo: q.into_iter().fold(f64::INFINITY, f64::min).next_down(),
            hi: q.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
        }
    }
    fn div(self, b: Self) -> R<Self> {
        if b.lo <= 0. || !b.hi.is_finite() {
            return Err(unsupported("area proof lost positive rational denominator"));
        }
        Ok(self.mul(Self {
            lo: (1. / b.hi).next_down(),
            hi: (1. / b.lo).next_up(),
        }))
    }
    fn sqrt(self) -> Self {
        Self {
            lo: self.lo.max(0.).sqrt().next_down().max(0.),
            hi: self.hi.max(0.).sqrt().next_up(),
        }
    }
    fn squared(self) -> Self {
        let a = self.lo * self.lo;
        let b = self.hi * self.hi;
        let lo = if self.lo <= 0. && self.hi >= 0. {
            0.
        } else {
            a.min(b).next_down().max(0.)
        };
        Self {
            lo,
            hi: a.max(b).next_up(),
        }
    }
    fn valid(self) -> bool {
        self.lo.is_finite() && self.hi.is_finite() && self.lo <= self.hi
    }
}
type Hom = [Interval; 3];
type Point = [Interval; 2];

fn point(p: Hom) -> R<Point> {
    Ok([p[0].div(p[2])?, p[1].div(p[2])?])
}
fn delta(a: Point, b: Point) -> Point {
    [a[0].sub(b[0]), a[1].sub(b[1])]
}
fn length(a: Point, b: Point) -> Interval {
    let [u, v] = delta(a, b);
    u.squared().add(v.squared()).sqrt()
}
fn det(a: Point, b: Point) -> Interval {
    a[0].mul(b[1]).sub(a[1].mul(b[0]))
}

fn split([a, b, c]: [Hom; 3]) -> [[Hom; 3]; 2] {
    let mid = |a: Hom, b: Hom| std::array::from_fn(|i| a[i].add(b[i]).mul(Interval::exact(0.5)));
    let ab = mid(a, b);
    let bc = mid(b, c);
    let x = mid(ab, bc);
    [[a, ab, x], [x, bc, c]]
}

fn bound([a, m, b]: [Hom; 3]) -> R<(Interval, Interval)> {
    let (a, m, b) = (point(a)?, point(m)?, point(b)?);
    // A convex positive rational Bézier lies between its chord and its
    // Euclidean control triangle. Variation diminishing bounds arc
    // length by the control polygon. The existing quadrant certificate
    // proves consistent traversal and injectivity of the span family.
    let chord = length(a, b);
    let legs = length(a, m).add(length(m, b));
    let wedge = det(a, b).mul(Interval::exact(0.5));
    let triangle = det(delta(m, a), delta(b, a)).mul(Interval::exact(0.5));
    let area = Interval {
        lo: wedge.lo,
        hi: wedge.add(triangle).hi,
    };
    let length = Interval {
        lo: chord.lo,
        hi: legs.hi,
    };
    if !length.valid() || !area.valid() {
        return Err(unsupported("rational span area interval is not finite"));
    }
    Ok((length, area))
}

fn normalized_quarter(weight: f64, width: f64) -> R<(Interval, Interval)> {
    if !(weight.is_finite() && weight > 0. && width.is_finite() && width > 0.) {
        return Err(unsupported("positive finite area precision required"));
    }
    let z = Interval::exact(0.);
    let o = Interval::exact(1.);
    let w = Interval::exact(weight);
    let mut pending = vec![([[o, z, o], [w, w, w], [z, o, o]], 0)];
    let mut total = (z, z);
    // Area queries may request arbitrarily small enclosures. Keep the
    // refinement budget independent of the geometry-validity decision.
    for _ in 0..(1 << 20) {
        let Some((span, depth)) = pending.pop() else {
            if total.0.width() <= width && total.1.width() <= width {
                return Ok(total);
            }
            return Err(unsupported(
                "accumulated interval rounding exceeds requested precision",
            ));
        };
        let (l, a) = bound(span)?;
        let part = width * 2f64.powi(-depth) * 0.875;
        if l.width() <= part && a.width() <= part {
            total = (total.0.add(l), total.1.add(a));
        } else if depth == 24 {
            return Err(unsupported(
                "can construct the rational geometry but not certify this area precision",
            ));
        } else {
            let [left, right] = split(span);
            pending.push((right, depth + 1));
            pending.push((left, depth + 1));
        }
    }
    Err(unsupported(
        "rational area enclosure exhausted its refinement budget",
    ))
}

fn finish(area: Interval, error: f64) -> R<AreaBounds> {
    if !(area.valid() && area.lo > 0. && area.width() <= error) {
        return Err(unsupported(
            "could not bound the positive physical area to this precision",
        ));
    }
    Ok(AreaBounds {
        lower: area.lo,
        upper: area.hi,
    })
}

pub(crate) fn planar_bounds(body: &BrepBodyV2, t: f64, error: f64) -> R<AreaBounds> {
    // The proof fixes the actual CCW exterior or reversed inner loop.
    // In the latter case, subtract its physical area from the unchanged
    // cutter rectangle, with outward bounds on the original UV extents.
    let rim = verify_planar_product(body, t)?;
    let radius_squared = Interval::exact(rim.radius).squared();
    let scale = radius_squared.mul(Interval::exact(4.));
    let budget = (error / (1.125 * scale.hi)).next_down();
    let (_, quarter) = normalized_quarter(rim.middle_weight, budget)?;
    let disk = quarter.mul(scale);
    if rim.hole {
        let domain = &body.faces[0].domain;
        let span =
            |d: crate::brep::v2::ParameterRange| Interval::exact(d.max).sub(Interval::exact(d.min));
        return finish(span(domain.u).mul(span(domain.v)).sub(disk), error);
    }
    finish(disk, error)
}

pub(crate) fn strip_bounds(radius: f64, weight: f64, height: f64, error: f64) -> R<AreaBounds> {
    let scale = Interval::exact(4.)
        .mul(Interval::exact(radius))
        .mul(Interval::exact(height));
    let budget = (error / (1.125 * scale.hi)).next_down();
    let (arc, _) = normalized_quarter(weight, budget)?;
    finish(arc.mul(scale), error)
}

#[cfg(test)]
mod tests {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        measure::spline_area_bounds,
        session::KernelSessionV2,
        PCurve2D,
    };
    use serde_json::{json, Value};

    const TOL: f64 = 1e-9;
    const ERROR: f64 = 2e-8;
    const OUTPUTS: [&str; 4] = ["below", "above", "disk", "surround"];

    fn cut(weight: Option<f64>) -> KernelSessionV2 {
        let mut case: Value = serde_json::from_str(include_str!(
            "../../../../tests/kernel_blind_freeform/periodic_strip_case.json"
        ))
        .unwrap();
        let commands = case["commands"].as_array_mut().unwrap();
        if let Some(w) = weight {
            let controls = commands[0]["controls"].as_array_mut().unwrap();
            for i in [1, 3, 5, 7] {
                controls[i][3] = json!(w);
            }
        }
        let mut s = KernelSessionV2::new("literal-periodic-area").unwrap();
        for c in commands {
            s.execute(serde_json::from_value::<KernelCommandV2>(c.clone()).unwrap())
                .unwrap();
        }
        s
    }

    #[test]
    fn native_strip_disk_and_surround_enclose_literal_rational_areas() {
        // High-precision independent quadrature of |C'| and (x y'−y x')/2
        // for the actual homogeneous controls, then the true respective
        // heights or finite rectangle difference. The second case is
        // visibly noncircular and cannot pass a hidden pi*radius formula.
        let cases = [
            (
                None,
                [
                    2.356194490192345,
                    3.9269908169872416,
                    0.7853981633974483,
                    3.2146018366025517,
                ],
            ),
            (
                Some(0.5),
                [
                    2.2888989923101023,
                    3.8148316538501705,
                    0.7363998587187151,
                    3.263600141281285,
                ],
            ),
        ];
        for (weight, expected) in cases {
            let s = cut(weight);
            for (id, target) in OUTPUTS.into_iter().zip(expected) {
                let b = s.body(&EntityIdV2(id.into())).unwrap();
                let a = spline_area_bounds(b, TOL, ERROR).unwrap();
                assert!(
                    a.lower <= target
                        && target <= a.upper
                        && (a.upper - a.lower).next_up() <= ERROR,
                    "{id} weight={weight:?}: {a:?}, expected {target}"
                );
            }
        }
    }

    #[test]
    fn area_query_rejects_a_mismatched_native_hole_pcurve() {
        let s = cut(Some(0.5));
        let mut b = s.body(&EntityIdV2("surround".into())).unwrap().clone();
        let [hole] = b.faces[0].inner_loops.as_slice() else {
            panic!("no owned hole")
        };
        let ring = b.loops.iter().find(|l| &l.id == hole).unwrap();
        let usage = b
            .coedges
            .iter_mut()
            .find(|u| u.id == ring.coedges[0])
            .unwrap();
        let PCurve2D::NurbsCurve { control_points, .. } = &mut usage.pcurve else {
            panic!("hole edge lost its rational trim");
        };
        // Keep the complete signed topology and every 3D master untouched.
        // Even this positive-weight, same-endpoints UV edit breaks the
        // actual curve-on-surface proof and must not be measured.
        control_points[1].weight = 0.625;
        assert!(spline_area_bounds(&b, TOL, ERROR).is_err());
    }
}
