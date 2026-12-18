//! Analytic volume and centroid of the exact unit-weight closed ridge.
use super::{placed, unsupported, Iv, SolidMoments};
use crate::brep::v2::{validate::ClosedRidgeProof, BrepBodyV2, BrepV2Error};
use tomo_geom::Vec3;

const OP: &str = "volume_centroid";

pub(super) fn closed_ridge_moments(
    body: &BrepBodyV2,
    proof: ClosedRidgeProof,
) -> Result<SolidMoments, BrepV2Error> {
    let (volume, local) = local_moments(
        proof.width,
        proof.split_y,
        proof.length,
        proof.eave_z,
        proof.ridge_middle_control_z,
    )?;
    let feature = proof
        .width
        .min(proof.split_y)
        .min(proof.length - proof.split_y)
        .min(proof.eave_z);
    let budget = (feature * 1e-6).min(1e-6);
    let centroid = placed(
        body.placement.frame().origin,
        body.placement.world_vector(local)?,
        budget,
    )?;
    Ok(SolidMoments { volume, centroid })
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
        || crest <= eave
    {
        return Err(unsupported(OP, "invalid closed ridge dimensions"));
    }
    let i = Iv::exact;
    let div = |n: Iv, d: Iv| {
        n.deweight(d)
            .map_err(|_| unsupported(OP, "closed ridge moment denominator is not certified"))
    };

    // Both bands have the same height function H(u,q)=eave+delta*B(u)*q,
    // B=2u(1-u), with q increasing from the exterior eave toward the ridge.
    // Integral B = 1/3, Integral B² = 2/15, hence the normalized section
    // mean is e+delta/6 and mean(H²/2) is e²/2+e*delta/6+delta²/45.
    // Normalize heights first to keep the squared terms representable.
    let scale = i(crest);
    let e = div(i(eave), scale)?;
    let delta = div(i(crest).minus(i(eave)), scale)?;
    let mean = e.plus(div(delta, i(6.))?);
    let mz = e
        .times(e)
        .scale(0.5)
        .plus(div(e.times(delta), i(6.))?)
        .plus(div(delta.times(delta), i(45.))?);
    let volume = i(width).times(i(length)).times(scale.times(mean));
    let z = scale.times(div(mz, mean)?);

    // A band's mass-weighted q average is 1/2 + delta/(36*mean).
    // For south length a=split, y=a*q. For north b=length-a, y=length-b*q.
    // Weight by a:b and simplify to ybar = length/2 +
    // (split-length/2)*delta/(18*mean). It shifts toward a noncentral ridge.
    let mid_y = i(length).scale(0.5);
    let bias = div(delta, mean.scale(18.))?;
    let y = mid_y.plus(i(split).minus(mid_y).times(bias));

    let value = |enclosure: Iv| {
        let span = enclosure.hi - enclosure.lo;
        if !enclosure.lo.is_finite()
            || !enclosure.hi.is_finite()
            || enclosure.lo <= 0.
            || enclosure.hi < enclosure.lo
            || span.next_up() > enclosure.lo * 2e-12
        {
            return Err(unsupported(
                OP,
                "closed ridge moment interval is not sufficiently tight",
            ));
        }
        Ok(enclosure.lo + span * 0.5)
    };
    Ok((value(volume)?, Vec3::new(width * 0.5, value(y)?, value(z)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_closed_ridge_local_moments_match_rational_oracle() {
        let close = |x: f64, y: f64| assert!((x - y).abs() < 2e-14, "{x} != {y}");
        let (volume, centered) = local_moments(2., 1., 2., 2., 2.5).unwrap();
        close(volume, 25. / 3.);
        close(centered.x, 1.);
        close(centered.y, 1.);
        close(centered.z, 391. / 375.);

        let (volume, south) = local_moments(2., 1., 4., 2., 2.5).unwrap();
        let (_, north) = local_moments(2., 3., 4., 2., 2.5).unwrap();
        close(volume, 50. / 3.);
        close(south.x, 1.);
        close(south.y, 149. / 75.);
        close(north.y, 151. / 75.);
        close(south.y + north.y, 4.);
        close(south.z, 391. / 375.);
        close(north.z, south.z);
    }
}
