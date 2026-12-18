//! Outward moments of the exact-three-halves closed rational ridge.
use super::{placed, unsupported, Iv, SolidMoments};
use crate::brep::v2::{validate::BoundedRationalClosedRidgeProof, BrepBodyV2, BrepV2Error};
use tomo_geom::Vec3;

const OP: &str = "volume_centroid";
const W_RIDGE: f64 = 1.5;
const TERMS: u32 = 40; // Even: the truncated alternating sum is a lower bound.

/// Only the distinct rational certificate authorizes this computation.
pub(super) fn closed_ridge_rational_moments(
    body: &BrepBodyV2,
    proof: BoundedRationalClosedRidgeProof,
) -> Result<SolidMoments, BrepV2Error> {
    let p = proof.geometry();
    let (volume, local) = local_moments(
        p.width,
        p.split_y,
        p.length,
        p.eave_z,
        p.ridge_middle_control_z,
    )?;
    let feature = p
        .width
        .min(p.split_y)
        .min(p.length - p.split_y)
        .min(p.eave_z.min(p.ridge_middle_control_z));
    let budget = (feature * 1e-6).min(1e-6);
    let centroid = placed(
        body.placement.frame().origin,
        body.placement.world_vector(local)?,
        budget,
    )?;
    Ok(SolidMoments { volume, centroid })
}

fn divide(a: Iv, d: Iv) -> Result<Iv, BrepV2Error> {
    a.deweight(d).map_err(|_| {
        unsupported(
            OP,
            "rational closed ridge moment denominator is not certified",
        )
    })
}

/// Integral of [B/(1+B/2)]^n, B=2u(1-u), u in [0,1], for n=1,2,3.
fn r_integral(n: u32) -> Result<Iv, BrepV2Error> {
    let i = Iv::exact;
    let (num, den) = match n {
        1 => (1., 3.),
        2 => (2., 15.),
        3 => (2., 35.),
        _ => {
            return Err(unsupported(
                OP,
                "unsupported rational closed ridge moment order",
            ))
        }
    };
    let mut term = divide(i(num), i(den))?;
    let mut partial = i(0.);
    // The binomial series is sum_j (-1)^j C(n+j-1,j) M_(n+j)/2^j,
    // M_k = integral B^k = 2^k(k!)^2/(2k+1)!.
    // For k=n+j, M_(k+1)/M_k=(k+1)/(2k+3). Consecutive absolute
    // coefficient ratio is k(k+1)/(2(j+1)(2k+3)) <= n/4 <= 3/4,
    // so the next even/odd partial sums give a rigorous two-sided enclosure.
    for j in 0..TERMS {
        partial = if j % 2 == 0 {
            partial.plus(term)
        } else {
            partial.minus(term)
        };
        let k = n + j;
        let num = f64::from(k * (k + 1));
        let den = f64::from(2 * (j + 1) * (2 * k + 3));
        term = term.times(divide(i(num), i(den))?);
    }
    let bracket = Iv {
        lo: partial.lo,
        hi: partial.plus(term).hi,
    };
    if !bracket.lo.is_finite()
        || !bracket.hi.is_finite()
        || bracket.lo <= 0.
        || bracket.lo > bracket.hi
    {
        return Err(unsupported(
            OP,
            "rational closed ridge series failed to enclose a positive moment",
        ));
    }
    Ok(bracket)
}

fn result_value(v: Iv) -> Result<f64, BrepV2Error> {
    let span = v.hi - v.lo;
    if !v.lo.is_finite()
        || !v.hi.is_finite()
        || v.lo <= 0.
        || v.hi < v.lo
        || span.next_up() > (v.lo * 2e-12).next_down()
    {
        return Err(unsupported(
            OP,
            "rational closed ridge moment interval is not sufficiently tight",
        ));
    }
    Ok(v.lo + span * 0.5)
}

fn local_moments(
    width: f64,
    split: f64,
    length: f64,
    eave: f64,
    crest: f64,
) -> Result<(f64, Vec3), BrepV2Error> {
    if ![width, split, length, eave, crest]
        .into_iter()
        .all(|n| n.is_finite() && n > 0.)
        || split >= length
    {
        return Err(unsupported(OP, "invalid rational closed ridge dimensions"));
    }
    let i = Iv::exact;
    let scale = i(eave.max(crest));
    let e = divide(i(eave), scale)?;
    let k = divide(i(crest).minus(i(eave)), scale)?.scale(W_RIDGE);
    let [r1, r2, r3] = [r_integral(1)?, r_integral(2)?, r_integral(3)?];

    // In either physical Y band, q runs from the outside eave toward
    // the seam. Set r=B/(1+B/2), g=r/2. The normalized height is e+k*r*q,
    // with projected Jacobian relative to the band's area of 1+qE,
    // E=-[(u-1/2)g]'. Since r=0 at both ends, integration by parts gives
    // integral r^n E= -n R_(n+1)/(2(n+1)). Thus mean(height)=e+I1 and
    // mean(height²/2)=e²/2+e*I1+I2/2 without a quadrature or mesh.
    let i1 = k.times(r1.minus(divide(r2, i(6.))?)).scale(0.5);
    let i2 = divide(k.times(k).times(r2.minus(r3.scale(0.25))), i(3.))?;
    let mean = e.plus(i1);
    let mz = e.times(e).scale(0.5).plus(e.times(i1)).plus(i2.scale(0.5));
    let volume = i(width).times(i(length)).times(scale.times(mean));
    let z = scale.times(divide(mz, mean)?);

    // For unequal band lengths, the q-weighted normalized height minus
    // half the height mean is k*(R1-R2/4)/12. Weight each mirrored band's
    // physical Y moment by its length and simplify their common mean.
    let mid_y = i(length).scale(0.5);
    let bias = divide(k.times(r1.minus(r2.scale(0.25))), mean.scale(6.))?;
    let y = mid_y.plus(i(split).minus(mid_y).times(bias));

    Ok((
        result_value(volume)?,
        Vec3::new(width * 0.5, result_value(y)?, result_value(z)?),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rational_closed_ridge_unit_scale_bump_and_dip_match_independent_oracles() {
        // Independently bracketed with exact fractions and 96 terms:
        // bump V in [8.3948549653007886911095869, 8.3948549653007886911095870]
        // bump z in [1.0507386261923537661118933, 1.0507386261923537661118934]
        // dip V in [7.6051450346992113088904130, 7.6051450346992113088904131]
        // dip z in [0.9521683648479502095770068, 0.9521683648479502095770069]
        // The dip tests the analytic helper only; the current shape receipt
        // admits a positive bump, so this does not enable a concave ridge.
        let close = |x: f64, y: f64| assert!((x - y).abs() <= 2e-13, "{x} != {y}");
        for (crest, v, z) in [
            (2.5, 8.394_854_965_300_789, 1.050_738_626_192_353_8),
            (1.5, 7.605_145_034_699_211, 0.952_168_364_847_950_2),
        ] {
            let (volume, center) = local_moments(2., 1., 2., 2., crest).unwrap();
            close(volume, v);
            close(center.x, 1.);
            close(center.y, 1.);
            close(center.z, z);
        }
        let (_, south) = local_moments(2., 1., 4., 2., 2.5).unwrap();
        let (_, north) = local_moments(2., 3., 4., 2., 2.5).unwrap();
        close(south.y, 1.984_772_050_959_451_2);
        close(north.y, 2.015_227_949_040_549);
        close(south.y + north.y, 4.);
    }
}
