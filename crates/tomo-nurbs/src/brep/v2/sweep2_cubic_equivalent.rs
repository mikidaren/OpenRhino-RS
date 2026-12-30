//! Verification-only inverse homogeneous Bézier elevation for weighted
//! Sweep2. The persisted surface, directed cubic masters and UVs stay intact.
use super::{projection::Dyadic as D, sweep_extrude::validate_ruled_sections};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;

fn homogeneous(p: ControlPoint) -> Option<[D; 4]> {
    let w = D::from_f64(p.weight).ok()?;
    Some([
        w.mul(D::from_f64(p.pos.x).ok()?).ok()?,
        w.mul(D::from_f64(p.pos.y).ok()?).ok()?,
        w.mul(D::from_f64(p.pos.z).ok()?).ok()?,
        w,
    ])
}

fn rail(row: &[ControlPoint], knots: &[f64]) -> Option<NurbsCurve> {
    let &[p0, p1, p2, p3] = row else { return None };
    let [q0, q1, q2, q3] = [
        homogeneous(p0)?,
        homogeneous(p1)?,
        homogeneous(p2)?,
        homogeneous(p3)?,
    ];
    let three = D::from_f64(3.).ok()?;
    let half = D::from_f64(0.5).ok()?;
    let mut middle = [D::ZERO; 4];
    for i in 0..4 {
        // Degree elevation maps (A,B,C) to
        // (A,(A+2B)/3,(2B+C)/3,C). Verify the complete
        // homogeneous row by cross-multiplication, with no tolerance.
        let twice = q1[i].mul(three).ok()?.sub(q0[i]).ok()?;
        middle[i] = twice.mul(half).ok()?;
        if twice
            .add(q3[i])
            .ok()?
            .sub(q2[i].mul(three).ok()?)
            .ok()?
            .significand
            != 0
        {
            return None;
        }
    }
    let w = middle[3].to_f64().ok()?;
    if w <= 0. {
        return None;
    }
    let xyz = |i: usize| middle[i].div_exact(middle[3]).ok()?.to_f64().ok();
    let m = ControlPoint::new(Vec3::new(xyz(0)?, xyz(1)?, xyz(2)?), w);
    NurbsCurve::new(2, knots.to_vec(), vec![p0, m, p3], false).ok()
}

/// The two V rows share positive quadratic weights and exactly elevate to
/// the actual cubic net. Apply the existing whole-chart nonfolding proof to
/// the equivalent rows. This temporary surface is only for certified area.
pub(super) fn quadratic_equivalent(s: &NurbsSurface, tol: f64) -> Option<NurbsSurface> {
    if (s.degree_u, s.num_u, s.degree_v, s.num_v) != (1, 2, 3, 4) || s.control_points.len() != 8 {
        return None;
    }
    let &[u0, u1, u2, u3] = s.knots_u.as_slice() else {
        return None;
    };
    let &[v0, v1, v2, v3, v4, v5, v6, v7] = s.knots_v.as_slice() else {
        return None;
    };
    if u0 != u1
        || u2 != u3
        || !(u1 < u2)
        || [v0, v1, v2] != [v3; 3]
        || [v5, v6, v7] != [v4; 3]
        || !(v3 < v4)
    {
        return None;
    }
    let knots = [v3, v3, v3, v4, v4, v4];
    let a = rail(&s.control_points[..4], &knots)?;
    let b = rail(&s.control_points[4..], &knots)?;
    validate_ruled_sections(&a, &b, tol).ok()?;
    NurbsSurface::new(
        1,
        2,
        s.knots_u.clone(),
        knots.to_vec(),
        2,
        3,
        [a.control_points, b.control_points].concat(),
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_inhomogeneous_coordinate_ulp_cannot_pass_as_exact_degree_elevation() {
        let row = [
            ControlPoint::new(Vec3::new(0., 0., 0.), 1.),
            ControlPoint::new(Vec3::new(1., 0.5, 0.), 1.),
            ControlPoint::new(Vec3::new(2.5, 0.25, 0.), 2.),
            ControlPoint::new(Vec3::new(3., 0., 0.), 4.),
        ];
        let knots = [0., 0., 0., 1., 1., 1.];
        let proof = rail(&row, &knots).expect("exact elevation");
        assert_eq!(
            proof.control_points[1],
            ControlPoint::new(Vec3::new(1.5, 0.75, 0.), 1.)
        );
        let mut different = row;
        different[2].pos.y = different[2].pos.y.next_up();
        assert!(rail(&different, &knots).is_none());
        let mut different = row;
        different[2].weight = different[2].weight.next_up();
        assert!(rail(&different, &knots).is_none());
    }
}
