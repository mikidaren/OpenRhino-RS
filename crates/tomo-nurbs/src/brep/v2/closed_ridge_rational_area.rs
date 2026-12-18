//! Direct outward area of the exact-three-halves closed rational ridge.
use super::{interval_norm, unsupported, AreaBounds, Iv};
use crate::brep::v2::{validate::BoundedRationalClosedRidgeProof, BrepV2Error};

const OP: &str = "spline_area";
// At most 2 bands × (512/2) × 512 cells at the finest grid. Earlier
// dyadic grids together add less than one third of that evaluation count.
const MAX_GRID: u32 = 512;

pub(super) fn closed_ridge_rational_area_bounds(
    proof: BoundedRationalClosedRidgeProof,
    area_error: f64,
) -> Result<AreaBounds, BrepV2Error> {
    let p = proof.geometry();
    local_area(
        p.width,
        p.split_y,
        p.length,
        p.eave_z,
        p.ridge_middle_control_z,
        area_error,
    )
}

fn refuse(why: &str) -> BrepV2Error {
    unsupported(OP, why)
}

fn divide(a: Iv, b: Iv) -> Result<Iv, BrepV2Error> {
    a.deweight(b)
        .map_err(|_| refuse("rational closed ridge has no finite positive area denominator"))
}

fn width(a: Iv) -> Result<f64, BrepV2Error> {
    if !a.lo.is_finite() || !a.hi.is_finite() || a.lo > a.hi {
        return Err(refuse(
            "rational closed ridge area enclosure is not representable",
        ));
    }
    let w = (a.hi - a.lo).next_up();
    if !w.is_finite() {
        return Err(refuse(
            "rational closed ridge area enclosure is not representable",
        ));
    }
    Ok(w)
}

fn nonnegative(a: Iv) -> Iv {
    Iv {
        lo: a.lo.max(0.),
        hi: a.hi,
    }
}

/// Exact dyadic column endpoints lie in [0,1/2]. Over that half,
/// s=u(1-u) increases, while x=1-2u decreases. Consequently
/// g=s/(1+s) increases and x/(1+s)^2, x²/(2(1+s)^2) decrease.
struct Column {
    g: Iv,
    x_over_d2: Iv,
    x2_over_two_d2: Iv,
}

impl Column {
    fn endpoint(u: f64) -> Result<[Iv; 3], BrepV2Error> {
        // With MAX_GRID=512, the dyadic endpoint products/additions here
        // (including squaring D) need fewer than 39 binary digits: exact.
        let i = Iv::exact;
        let s = u * (1. - u);
        let d = 1. + s;
        let x = 1. - 2. * u;
        Ok([
            divide(i(s), i(d))?,
            divide(i(x), i(d * d))?,
            divide(i(0.5 * x * x), i(d * d))?,
        ])
    }

    fn new(u0: f64, u1: f64) -> Result<Self, BrepV2Error> {
        let a = Self::endpoint(u0)?;
        let z = Self::endpoint(u1)?;
        Ok(Self {
            g: nonnegative(Iv {
                lo: a[0].lo,
                hi: z[0].hi,
            }),
            x_over_d2: nonnegative(Iv {
                lo: z[1].lo,
                hi: a[1].hi,
            }),
            x2_over_two_d2: nonnegative(Iv {
                lo: z[2].lo,
                hi: a[2].hi,
            }),
        })
    }
}

fn cell_excess(
    col: &Column,
    q: Iv,
    wide: Iv,
    band: Iv,
    three_delta: Iv,
) -> Result<Iv, BrepV2Error> {
    let i = Iv::exact;
    // Fixed-Y graph chart with q fraction measured from the eave.
    // In suitable signs the normal's components are
    // G=H*W*(1-q*g+q*x²/(2D²)); P=H*q*3*delta*x/D²;
    // C=W*3*delta*g*(1-q*g), because k'g=k*g', k=3*delta*g.
    // Floor and wall area are independent of the interior bump. Integrate
    // only the roof excess over its planar projection:
    // sqrt(G²+P²+C²)-G=(P²+C²)/(sqrt(G²+P²+C²)+G).
    let one_minus_qg = i(1.).minus(q.times(col.g));
    let g = band
        .times(wide)
        .times(one_minus_qg.plus(q.times(col.x2_over_two_d2)));
    let p = band.times(q).times(three_delta).times(col.x_over_d2);
    let c = wide.times(three_delta).times(col.g).times(one_minus_qg);
    if !g.lo.is_finite() || g.lo <= 0. {
        return Err(refuse(
            "rational closed ridge area lost its positive projected Jacobian",
        ));
    }
    // Normalize all three components by one positive scale before squaring;
    // avoid overflowing an otherwise finite area merely to take its norm.
    let scale = [g, p, c]
        .iter()
        .map(|x| x.lo.abs().max(x.hi.abs()))
        .fold(0., f64::max);
    if !scale.is_finite() || scale <= 0. {
        return Err(refuse(
            "rational closed ridge area components are not representable",
        ));
    }
    let g = divide(g, i(scale))?;
    let p = nonnegative(divide(p, i(scale))?);
    let c = nonnegative(divide(c, i(scale))?);
    let square = p.times(p).plus(c.times(c));
    let denominator = interval_norm([g, p, c]).plus(g);
    let v = nonnegative(divide(square, denominator)?.scale(scale));
    width(v)?;
    Ok(v)
}

fn roof_excess(wide: Iv, bands: &[Iv], three_delta: Iv, n: u32) -> Result<Iv, BrepV2Error> {
    let i = Iv::exact;
    let step = 1. / f64::from(n);
    let measure = step * step; // Dyadic and exact.
    let mut total = i(0.);
    for col in 0..n / 2 {
        let a = f64::from(col) * step;
        let z = f64::from(col + 1) * step;
        let column = Column::new(a, z)?;
        let mut row_sum = i(0.);
        for row in 0..n {
            let q = Iv {
                lo: f64::from(row) * step,
                hi: f64::from(row + 1) * step,
            };
            for &band in bands {
                let cell = cell_excess(&column, q, wide, band, three_delta)?;
                row_sum = row_sum.plus(cell.scale(measure));
            }
        }
        // Weight before adding, so an unscaled sum cannot overflow when
        // its integral is finite. Group rows to reduce rounding inflation.
        total = total.plus(row_sum);
    }
    // Reflect in u once. If there is only one band, the two certified band
    // lengths match exactly, so reflect the band contribution as well.
    Ok(nonnegative(total.scale(if bands.len() == 1 {
        4.
    } else {
        2.
    })))
}

fn local_area(
    w: f64,
    split: f64,
    length: f64,
    eave: f64,
    crest: f64,
    area_error: f64,
) -> Result<AreaBounds, BrepV2Error> {
    if !area_error.is_finite() || area_error <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "area_error",
            reason: "must be positive and finite".into(),
        });
    }
    if ![w, split, length, eave, crest]
        .into_iter()
        .all(|x| x.is_finite() && x > 0.)
        || split >= length
        || crest <= eave
    {
        return Err(refuse("invalid rational closed ridge area dimensions"));
    }
    let i = Iv::exact;
    let three_delta = i(crest).minus(i(eave)).scale(3.);
    let bands = [i(split), i(length).minus(i(split))];
    let bands = if split * 2. == length {
        &bands[..1]
    } else {
        &bands[..]
    };

    // Bottom + roof projection + 4 exact exterior rectangles. Their roof
    // edges have the constant eave height, and the internal ridge adds
    // neither wall nor extra projected area.
    let base = i(w)
        .times(i(length))
        .scale(2.)
        .plus(i(eave).scale(2.).times(i(w).plus(i(length))));
    if width(base)? > area_error {
        return Err(refuse(
            "requested rational closed ridge area precision cannot be represented",
        ));
    }
    let mut n = 8;
    loop {
        let total = base.plus(roof_excess(i(w), bands, three_delta, n)?);
        if width(total)? <= area_error && total.lo > 0. {
            return Ok(AreaBounds {
                lower: total.lo,
                upper: total.hi,
            });
        }
        if n == MAX_GRID {
            return Err(refuse(
                "rational closed ridge area exceeded its dyadic cell budget",
            ));
        }
        n *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_ridge_area_encloses_independent_combined_area() {
        let bounds = local_area(2., 1., 2., 2., 2.5, 0.02).unwrap();
        let independent = 24.163_697_654_372_555;
        // Independent exact-rational 64² enclosure:
        // [24.15696618792140, 24.17073035424296].
        assert!(bounds.lower <= independent && independent <= bounds.upper);
        assert!(bounds.lower >= 24. && bounds.upper <= 24. + 11. / 32.);
        assert!((bounds.upper - bounds.lower).next_up() <= 0.02);
    }

    #[test]
    fn weighted_ridge_area_refuses_unrepresentable_requested_width() {
        assert!(matches!(
            local_area(2., 1., 2., 2., 2.5, 1e-16),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "spline_area",
                ..
            })
        ));
    }
}
