//! Circular trims shared by flat end faces and straight cylindrical walls.
//! Sampled in metres, with a common angular subdivision for opposing arcs.
use super::*;
use std::f64::consts::TAU;
pub(super) fn arc(
    out: &mut Vec<Vec3>,
    f: Frame,
    r: f64,
    a: Vec3,
    b: Vec3,
    positive: bool,
) -> R<()> {
    let x = a - f.p;
    let y = f.z.cross(x);
    let q = b - f.p;
    if r <= 0.
        || [x, q]
            .iter()
            .any(|v| (v.length() - r).abs() > 1e-6 || v.dot(f.z).abs() > 1e-6)
    {
        return Err("invalid circular trim".into());
    }
    let sign = if positive { 1. } else { -1. };
    let sweep = if a == b {
        TAU
    } else {
        (sign * q.dot(y).atan2(q.dot(x))).rem_euclid(TAU)
    };
    let step = (2. * (1. - 0.0004 / r).clamp(-1., 1.).acos()).clamp(TAU / 2048., TAU / 32.);
    let n = (sweep / step).ceil() as usize;
    for i in 1..n {
        let (s, c) = (sign * sweep * i as f64 / n as f64).sin_cos();
        out.push(f.p + x * c + y * s)
    }
    Ok(())
}
pub(super) fn wall(
    mesh: &mut Mesh,
    rings: &[Vec<Vec3>],
    f: Frame,
    r: f64,
    reversed: bool,
) -> R<()> {
    let height = |p: Vec3| (p - f.p).dot(f.z);
    let radial = |p: Vec3| p - f.p - f.z * height(p);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &p in rings.iter().flatten() {
        lo = lo.min(height(p));
        hi = hi.max(height(p));
        if (radial(p).length() - r).abs() > 1e-6 {
            return Err("cylinder radius mismatch".into());
        }
    }
    if hi - lo < 1e-9 {
        return Err("empty cylinder".into());
    }
    let dir = if reversed { -1. } else { 1. };
    let mut rims = [0., 0.];
    for ring in rings {
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if (height(a) - height(b)).abs() > 1e-7 {
                if radial(a).distance(radial(b)) > 1e-6 {
                    return Err("oblique cylinder trim".into());
                }
                continue;
            }
            let na = unit(radial(a))? * dir;
            let nb = unit(radial(b))? * dir;
            let sweep = na.cross(nb).length().atan2(na.dot(nb));
            if (height(a) - hi).abs() < 1e-7 {
                rims[1] += sweep;
                continue;
            }
            if (height(a) - lo).abs() > 1e-7 {
                return Err("interior cylinder trim".into());
            }
            rims[0] += sweep;
            let rise = f.z * (hi - lo);
            let base = mesh.positions.len() as u32;
            for (p, n) in [(a, na), (b, nb), (b + rise, nb), (a + rise, na)] {
                mesh.positions.push(xyz(p));
                mesh.normals.push(xyz(n))
            }
            let order = if (b - a).cross(rise).dot(na) > 0. {
                [0, 1, 2, 0, 2, 3]
            } else {
                [0, 2, 1, 0, 3, 2]
            };
            mesh.indices.extend(order.map(|i| base + i))
        }
    }
    if rims[0] <= 0. || (rims[0] - rims[1]).abs() > 1e-6 {
        return Err("inconsistent cylinder rims".into());
    }
    Ok(())
}
