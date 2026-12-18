//! Test-only weighted display certificate. The typed receipt currently
//! guarantees exactly 3/2 on the one shared interior ridge pole; never
//! reuse this formula after widening that receipt without carrying weight.
use super::*;
use crate::brep::v2::{
    measure::{interval_norm, Iv},
    validate::BoundedRationalClosedRidgeProof,
};

const WEIGHT: f64 = 1.5;
const DELTA: f64 = 0.5;

fn band_depth(proof: &ClosedRidgeProof, south: bool) -> Iv {
    if south {
        Iv::exact(proof.split_y)
    } else {
        Iv::exact(proof.length).minus(Iv::exact(proof.split_y))
    }
}

fn hessian(proof: &ClosedRidgeProof, south: bool) -> [Iv; 3] {
    let w = Iv::exact(proof.width);
    let l = band_depth(proof, south);
    let rise = Iv::exact(proof.ridge_middle_control_z)
        .minus(Iv::exact(proof.eave_z))
        .scale(WEIGHT);
    // S=N/D, with constant exterior center removed and Y pointing toward
    // the ridge. D>=1. Bound derivatives in L1 (hence bound their L2 norm).
    // N=(W(u-1/2), L q(1+δB), w Δ B q), D=1+δBq, B=2u(1-u).
    let nq = l.scale(1.25).plus(rise.scale(0.5));
    let n = w.scale(0.5).plus(nq);
    let nu = w.plus(l).plus(rise.scale(2.));
    let nuu = l.scale(2.).plus(rise.scale(4.));
    let nuq = l.plus(rise.scale(2.));
    // D_u<=1, D_q<=1/4, D_uu<=2, D_uq<=1, D_qq=0.
    // S_ij=N_ij/D -(N_i D_j+N_j D_i+N D_ij)/D² + 2N D_i D_j/D³.
    [
        nuu.plus(nu.scale(2.)).plus(n.scale(4.)),
        nuq.plus(nu.scale(0.25)).plus(nq).plus(n.scale(1.5)),
        nq.scale(0.5).plus(n.scale(0.125)),
    ]
}

fn dyadic_count(bound: f64, budget: f64) -> Result<usize, BrepV2Error> {
    if !bound.is_finite() || bound <= 0. || !budget.is_finite() || budget <= 0. {
        return Err(deg(
            "weighted closed ridge has unrepresentable derivative budget",
        ));
    }
    let mut count = 1usize;
    loop {
        let h = 1. / count as f64; // positive dyadic, exact under cap
        if (bound * (h * h)).next_up() <= budget {
            return Ok(count);
        }
        count = count
            .checked_mul(2)
            .filter(|n| *n < MAX_SEGMENTS)
            .ok_or_else(|| deg("weighted closed ridge subdivision exceeds display budget"))?;
    }
}

pub(super) fn common_grids(
    proof: &BoundedRationalClosedRidgeProof,
    tolerance: f64,
) -> Result<(Vec<f64>, Vec<f64>), BrepV2Error> {
    let geometry = proof.geometry();
    let south = hessian(geometry, true);
    let north = hessian(geometry, false);
    let a = south[0].plus(south[1]).hi.max(north[0].plus(north[1]).hi);
    let b = south[2].plus(south[1]).hi.max(north[2].plus(north[1]).hi);
    // Barycentric Taylor: E <= 1/2 ((Muu+Muq)du²+(Mqq+Muq)dq²).
    // Each arrow contribution <=t/4, so interpolation error <=t/4.
    let share = (tolerance * 0.25).next_down();
    let (nu, nv) = (dyadic_count(a, share)?, dyadic_count(b, share)?);
    budget(nu, nv * 2)?; // before either common grid or mesh allocation
    let grid = |n: usize| (0..=n).map(|i| i as f64 / n as f64).collect::<Vec<_>>();
    Ok((grid(nu), grid(nv)))
}

fn graph_point(
    proof: &ClosedRidgeProof,
    u: f64,
    v: f64,
    south: bool,
) -> Result<[Iv; 3], BrepV2Error> {
    let one = Iv::exact(1.);
    let u = Iv::exact(u);
    let v = Iv::exact(v);
    let q = if south { v } else { one.minus(v) };
    let b = u.times(one.minus(u)).scale(2.);
    let s = b.scale(DELTA);
    let mut d = one.plus(s.times(q));
    // Exact analytic lower bound; endpoint interval padding cannot cross it.
    d.lo = d.lo.max(1.);
    let div = |n: Iv| {
        n.deweight(d)
            .map_err(|_| deg("weighted closed ridge exact vertex enclosure failed"))
    };
    let w = Iv::exact(proof.width);
    let x = w.scale(0.5).plus(div(w.times(u.minus(Iv::exact(0.5))))?);
    let y = div(band_depth(proof, south).times(q).times(one.plus(s)))?;
    let y = if south {
        y
    } else {
        Iv::exact(proof.length).minus(y)
    };
    let h = Iv::exact(proof.eave_z);
    let rise = Iv::exact(proof.ridge_middle_control_z)
        .minus(h)
        .scale(WEIGHT);
    let z = h.plus(div(rise.times(b).times(q))?);
    Ok([x, y, z])
}

/// All final packed vertices are checked against true model coefficients,
/// not against another run of the renderer or a sampled interpolation test.
/// Combined with the whole-triangle Taylor bound there is no gap between
/// certification of the mathematical graph and of the rendered triangles.
pub(super) fn verify_packed_vertices(
    patch: &TriMesh,
    proof: &BoundedRationalClosedRidgeProof,
    u: &[f64],
    v: &[f64],
    south: bool,
    tolerance: f64,
) -> Result<(), BrepV2Error> {
    if u.len().checked_mul(v.len()) != Some(patch.positions.len()) {
        return Err(deg(
            "weighted closed ridge vertex grid changed after planning",
        ));
    }
    let worst = (tolerance * 0.5).next_down();
    for (i, &a) in u.iter().enumerate() {
        for (j, &b) in v.iter().enumerate() {
            let true_p = graph_point(proof.geometry(), a, b, south)?;
            let p = patch.positions[i * v.len() + j];
            if p.iter().any(|x| !x.is_finite()) {
                return Err(deg(
                    "weighted closed ridge produced a nonfinite packed vertex",
                ));
            }
            let error = interval_norm(std::array::from_fn(|axis| {
                true_p[axis].minus(Iv::exact(f64::from(p[axis])))
            }));
            if !error.hi.is_finite() || error.hi > worst {
                return Err(deg(
                    "weighted closed ridge packed vertex exceeds analytic error budget",
                ));
            }
        }
    }
    Ok(())
}
