//! Keep a certified orthogonal box's graph intact while moving one side.
use super::*;
use crate::brep::{placement::corner_budget, prism::TOL};
use PrismError::{InvalidDistance, WouldCollapse};

fn corner_code(point: Point, lo: Point, hi: Point) -> Result<u8> {
    let mut code = 0;
    for axis in 0..3 {
        if point[axis] == hi[axis] {
            code |= 1 << axis;
        } else if point[axis] != lo[axis] {
            return Err(UnsupportedGeometry);
        }
    }
    Ok(code)
}

fn bit(code: u8, axis: usize) -> i8 {
    ((code >> axis) & 1) as i8
}

// Integer corner codes preserve the local loop orientation without using
// face-name conventions, tolerances for planarity, or world coordinates.
fn support(ring: [u8; 4]) -> Result<(usize, bool)> {
    let [a, b, c, d] = ring;
    if (0..4).any(|i| (ring[i] ^ ring[(i + 1) % 4]).count_ones() != 1)
        || ((1u8 << a) | (1u8 << b) | (1u8 << c) | (1u8 << d)).count_ones() != 4
    {
        return Err(UnsupportedGeometry);
    }
    let axis = (0..3)
        .find(|&k| ring.iter().all(|&v| bit(v, k) == bit(a, k)))
        .ok_or(UnsupportedGeometry)?;
    let u = (axis + 1) % 3;
    let v = (axis + 2) % 3;
    let normal = (bit(b, u) - bit(a, u)) * (bit(c, v) - bit(b, v))
        - (bit(b, v) - bit(a, v)) * (bit(c, u) - bit(b, u));
    let upper = bit(a, axis) != 0;
    if normal != if upper { 1 } else { -1 } {
        return Err(UnsupportedGeometry);
    }
    Ok((axis, upper))
}

impl BrepBody {
    pub(super) fn resize_box_side(
        &self,
        trace: &validate::Trace<'_>,
        face_id: &str,
        distance: f64,
    ) -> Result<Self> {
        let a = &self.0;
        if (a.vertices.len(), a.edges.len(), a.coedges.len(), a.loops.len(), a.faces.len())
            != (8, 12, 24, 6, 6)
        {
            return Err(UnsupportedGeometry);
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in &a.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v.point[k]);
                hi[k] = hi[k].max(v.point[k]);
            }
        }
        let mut corners = 0u8;
        for v in &a.vertices {
            corners |= 1 << corner_code(v.point, lo, hi)?;
        }
        if corners != u8::MAX {
            return Err(UnsupportedGeometry);
        }
        let mut supports = 0u8;
        let mut picked = None;
        for (id, ring) in trace.simple_rings() {
            let [a, b, c, d] = ring.ok_or(UnsupportedGeometry)? else {
                return Err(UnsupportedGeometry);
            };
            let (axis, upper) = support([
                corner_code(*a, lo, hi)?,
                corner_code(*b, lo, hi)?,
                corner_code(*c, lo, hi)?,
                corner_code(*d, lo, hi)?,
            ])?;
            let slot = 1 << (2 * axis + usize::from(upper));
            if supports & slot != 0 {
                return Err(UnsupportedGeometry);
            }
            supports |= slot;
            if id == face_id {
                picked = Some((axis, upper));
            }
        }
        let (axis, upper) = picked.ok_or(UnsupportedGeometry)?;
        if supports != 0b11_1111 || axis == 2 {
            return Err(UnsupportedGeometry);
        }
        if !distance.is_finite() || distance.abs() <= TOL {
            return Err(InvalidDistance);
        }
        let (level, opposite, sign) = if upper {
            (hi[axis], lo[axis], 1.)
        } else {
            (lo[axis], hi[axis], -1.)
        };
        let moved = level + sign * distance;
        let span = (moved - opposite) * sign;
        if span <= TOL {
            return Err(WouldCollapse);
        }
        if !moved.is_finite() || !span.is_finite() || ((moved - level) * sign - distance).abs() > TOL {
            return Err(PrecisionLoss);
        }
        let place = self.placement();
        let mut local_delta = [0.; 3];
        local_delta[axis] = sign * distance;
        let requested = place.world_vector(Vec3::new(local_delta[0], local_delta[1], local_delta[2]))
            .map_err(|_| PrecisionLoss)?;
        let shortest = (0..3).fold(span.min(distance.abs()), |m, k| m.min(hi[k] - lo[k]));
        let budget = corner_budget(shortest);
        let mut edited = a.clone();
        for v in &mut edited.vertices {
            if v.point[axis] != level {
                continue;
            }
            let [x, y, z] = v.point;
            let start = place.world_point(Vec3::new(x, y, z)).map_err(|_| PrecisionLoss)?;
            v.point[axis] = moved;
            let [x, y, z] = v.point;
            let stop = place.world_point(Vec3::new(x, y, z)).map_err(|_| PrecisionLoss)?;
            let residual = (stop - start).distance(requested);
            if !residual.is_finite() || residual > budget {
                return Err(PrecisionLoss);
            }
        }
        edited.try_into()
    }
}
