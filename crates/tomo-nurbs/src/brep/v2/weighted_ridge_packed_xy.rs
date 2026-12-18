//! Scope: the bounded certified weighted two-panel graph, after canonical
//! packed ridge/eave replacement. Only the *interior* fixed-Y-row condition
//! of the old unit/equal-weight display is replaced here.
use super::*;

#[derive(Clone, Copy)]
struct I {
    lo: f64,
    hi: f64,
}
impl I {
    fn difference(a: f32, b: f32) -> Self {
        if a == b {
            return Self { lo: 0., hi: 0. };
        }
        // Both f32 values embed exactly in f64; the single subtraction
        // is enclosed rather than assumed exact for arbitrary exponents.
        let q = (a as f64) - (b as f64);
        Self {
            lo: q.next_down(),
            hi: q.next_up(),
        }
    }
    fn times(self, other: Self) -> Self {
        // Products of differences of finite binary32 coordinates fit f64.
        let terms = [
            self.lo * other.lo,
            self.lo * other.hi,
            self.hi * other.lo,
            self.hi * other.hi,
        ];
        Self {
            lo: terms.into_iter().fold(f64::INFINITY, f64::min).next_down(),
            hi: terms
                .into_iter()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        }
    }
}

fn positive_xy([p, q, r]: [[f32; 3]; 3]) -> bool {
    let dx0 = I::difference(q[0], p[0]);
    let dy0 = I::difference(q[1], p[1]);
    let dx1 = I::difference(r[0], p[0]);
    let dy1 = I::difference(r[1], p[1]);
    (dx0.times(dy1).lo - dy0.times(dx1).hi).next_down() > 0.
}

/// `xb=[0,packed_W]` and `yb` are the independently packed actual corner
/// limits of this validated roof band, not inferred extrema of this mesh.
/// The common ridge chain must already have been copied verbatim into both
/// panels, with the same `packed_split_y` used as their `yb` junction.
///
/// The actual prescribed grid triangulates a topological disk. Its packed
/// boundary maps one-to-one CCW around the rectangle; each interior triangle
/// has strictly positive XY orientation. For any generic interior point,
/// additivity of winding says the number of preimages is exactly one. At an
/// interior mesh edge/vertex positive adjacent triangle fans have positive
/// local degree, so multiple preimages there would force multiple preimages
/// in a neighborhood. This rules out folds, overlaps and holes in the *whole
/// piecewise-linear* patch, not merely at observed sample locations.
pub(super) fn certify_weighted_xy(
    mesh: &TriMesh,
    nu: usize,
    nv: usize,
    xb: [f32; 2],
    yb: [f32; 2],
) -> Result<(), BrepV2Error> {
    let [x0, x1] = xb;
    let [y0, y1] = yb;
    if nu < 2
        || nv < 2
        || ![x0, x1, y0, y1].iter().all(|p| p.is_finite())
        || !(x0 < x1 && y0 < y1)
        || nu.checked_mul(nv) != Some(mesh.positions.len())
        || mesh.positions.len() > u32::MAX as usize
        || (nu - 1).checked_mul(nv - 1).and_then(|n| n.checked_mul(6)) != Some(mesh.indices.len())
    {
        return Err(deg("invalid packed weighted ridge grid or bounds"));
    }
    let p = |i: usize, j: usize| mesh.positions[i * nv + j];
    if mesh.positions.iter().any(|p| {
        !p[0].is_finite() || !p[1].is_finite() || p[0] < x0 || p[0] > x1 || p[1] < y0 || p[1] > y1
    }) {
        return Err(deg(
            "packed weighted ridge point leaves its certified XY band",
        ));
    }
    let xy = |i, j| {
        let q = p(i, j);
        [q[0], q[1]]
    };
    if xy(0, 0) != [x0, y0]
        || xy(nu - 1, 0) != [x1, y0]
        || xy(nu - 1, nv - 1) != [x1, y1]
        || xy(0, nv - 1) != [x0, y1]
    {
        return Err(deg(
            "packed weighted ridge corners differ from the actual owner",
        ));
    }
    for (j, y) in [(0, y0), (nv - 1, y1)] {
        for i in 0..nu {
            if p(i, j)[1] != y || (i > 0 && p(i - 1, j)[0] >= p(i, j)[0]) {
                return Err(deg(
                    "packed weighted ridge U boundary is not a simple straight chain",
                ));
            }
        }
    }
    for (i, x) in [(0, x0), (nu - 1, x1)] {
        for j in 0..nv {
            if p(i, j)[0] != x || (j > 0 && p(i, j - 1)[1] >= p(i, j)[1]) {
                return Err(deg(
                    "packed weighted ridge V boundary is not a simple straight chain",
                ));
            }
        }
    }
    for (q, tri) in mesh.indices.chunks_exact(6).enumerate() {
        let (i, j) = (q / (nv - 1), q % (nv - 1));
        let a = (i * nv + j) as u32;
        let c = a + nv as u32;
        if tri != &[a, c, c + 1, a, c + 1, a + 1] {
            return Err(deg(
                "packed weighted ridge connectivity is not the natural grid disk",
            ));
        }
        let [ll, lr, ur, ul] = [p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)];
        if !positive_xy([ll, lr, ur]) || !positive_xy([ll, ur, ul]) {
            return Err(deg(
                "f32 projected weighted ridge triangle fails strict XY orientation",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(center: [f32; 2]) -> TriMesh {
        let mut mesh = display_mesh(&BodyId("packed weighted ridge disk witness".into()));
        for x in [0., 0.5, 1.] {
            for y in [0., 0.5, 1.] {
                let [x, y] = if x == 0.5 && y == 0.5 { center } else { [x, y] };
                mesh.positions.push([x, y, 2.]);
            }
        }
        for a in [0, 1, 3, 4] {
            let c = a + 3;
            mesh.indices.extend([a, c, c + 1, a, c + 1, a + 1]);
        }
        mesh
    }

    #[test]
    fn weighted_packed_grid_accepts_nonconstant_interior_y_but_not_a_fold_or_alias() {
        let good = sample([0.5, 0.625]);
        assert_ne!(good.positions[1][1], good.positions[4][1]);
        certify_weighted_xy(&good, 3, 3, [0., 1.], [0., 1.]).unwrap();
        let fold = sample([0.99, 0.1]);
        assert!(matches!(certify_weighted_xy(&fold,3,3,[0.,1.],[0.,1.]),
            Err(BrepV2Error::UnsupportedDegeneracy { reason, .. }) if reason.contains("strict XY orientation")));
        let mut alias = good;
        alias.indices.rotate_left(6);
        assert!(certify_weighted_xy(&alias, 3, 3, [0., 1.], [0., 1.]).is_err());
    }
}
