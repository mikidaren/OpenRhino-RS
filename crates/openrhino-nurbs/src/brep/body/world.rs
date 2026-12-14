//! Explicit work-plane input for the existing canonical profile constructor.
//! World points are transient. Neither fitted planes nor snapped seams.
use super::*;
use crate::brep::{placement::corner_budget, prism::TOL, profile::pierced::MAX_HOLES};
use openrhino_geom::Vec3;
use PrismError::InvalidProfile;

impl BrepBody {
    /// Metres. All rings must repeat their first world point exactly once.
    /// Roles and frame come from the caller; never infer them from the view.
    pub fn create_world_profile(
        shell_id: &str,
        outer: &[Point],
        holes: &[&[Point]],
        height: f64,
        placement: RigidPlacement,
    ) -> Result<Self> {
        if !height.is_finite() || height <= TOL {
            return Err(PrismError::InvalidDimensions);
        }
        if holes.len() > MAX_HOLES {
            return Err(InvalidProfile);
        }
        let mut shortest = height;
        let mut worst = 0_f64;
        let mut project = |ring: &[Point]| -> Result<Vec<[f64; 2]>> {
            if !(4..=129).contains(&ring.len()) || ring.first() != ring.last() {
                return Err(InvalidProfile);
            }
            let mut xy = Vec::with_capacity(ring.len() - 1);
            for &[x, y, z] in &ring[..ring.len() - 1] {
                let world = Vec3::new(x, y, z);
                let p = placement.local_point(world).map_err(|_| PrecisionLoss)?;
                if p.z.abs() > normal_roundoff(placement, world) {
                    return Err(InvalidProfile);
                }
                let back = placement
                    .world_point(Vec3::new(p.x, p.y, 0.))
                    .map_err(|_| PrecisionLoss)?;
                // Bound both measured errors and the input resolution. Exact
                // hits on a coarse f64 grid do not prove a thin feature safe.
                let scale = x.abs().max(y.abs()).max(z.abs());
                worst = worst
                    .max(p.z.abs())
                    .max(back.distance(world))
                    .max(f64::EPSILON * scale);
                xy.push([p.x, p.y]);
            }
            for (a, b) in xy.iter().zip(xy.iter().cycle().skip(1)) {
                let length = (a[0] - b[0]).hypot(a[1] - b[1]);
                if !length.is_finite() || length <= TOL {
                    return Err(InvalidProfile);
                }
                shortest = shortest.min(length);
            }
            Ok(xy)
        };
        let outer = project(outer)?;
        let mut inner = Vec::with_capacity(holes.len());
        for ring in holes {
            inner.push(project(ring)?);
        }
        if worst > corner_budget(shortest) {
            return Err(PrecisionLoss);
        }
        Self::create_profile_rings(
            shell_id,
            &outer,
            &inner.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            height,
            placement,
        )
    }
}

fn normal_roundoff(placement: RigidPlacement, point: Vec3) -> f64 {
    let f = placement.frame();
    let n = f.normal;
    if [n.x, n.y, n.z].iter().filter(|&&v| v != 0.).count() == 1 {
        return 0.; // A constant world coordinate needs no dot-product allowance.
    }
    // Only the normal component of rounding the final world sum contributes:
    // |n·δp| <= eps Σ |n_i p_i|. Use LOCAL scale for the matrix operations;
    // 512 eps covers two 128-eps frame defects and small dot-product errors.
    // Neither allowance bypasses the separate shortest-edge budget.
    let weighted = (n.x * point.x).abs() + (n.y * point.y).abs() + (n.z * point.z).abs();
    f64::EPSILON * (weighted + 512. * point.distance(f.origin))
}
