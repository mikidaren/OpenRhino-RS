//! Geometry-only references: no TOMO kernel entity, measure, or display data.
use std::f64::consts::{FRAC_PI_2, PI};
use tomo_geom::Vec3;

#[derive(Clone, Copy, Debug)]
pub(super) struct Mass {
    pub volume: f64,
    pub area: f64,
    pub centroid: Vec3,
}

// Normalize the section perpendicular to the selected rail, not the starting
// cap. An oblique extrusion has slanted caps but still constant rail length.
pub(super) fn prism_edge(a: Vec3, b: Vec3, rail: Vec3, size: f64, fillet: bool) -> Mass {
    let axis = rail.normalize();
    let proj = |v: Vec3| v - axis * axis.dot(v);
    let (pa, pb) = (proj(a), proj(b));
    let (la, lb) = (pa.length(), pb.length());
    let (u, v) = (pa * la.recip(), pb * lb.recip());
    let angle = u.cross(v).length().atan2(u.dot(v));
    let (loss, moment, setback, replacement) = if fillet {
        let half = angle / 2.;
        let turn = PI - angle;
        let setback = size / half.tan();
        let bisector = (u + v).normalize();
        let center = bisector * (size / half.sin());
        // Corner quadrilateral consists of two right triangles. Remove the
        // circular sector from that quadrilateral to isolate material loss.
        let tri = size * setback / 2.;
        let sector = size * size * turn / 2.;
        let sector_center = center - bisector * (4. * size * (turn / 2.).sin() / (3. * turn));
        let moment = (center * 2. + (u + v) * setback) * (tri / 3.) - sector_center * sector;
        (2. * tri - sector, moment, setback, size * turn)
    } else {
        let loss = size * size * angle.sin() / 2.;
        (
            loss,
            (u + v) * (size * loss / 3.),
            size,
            2. * size * (angle / 2.).sin(),
        )
    };
    assert!(setback > 0. && setback < la.min(lb));
    let face_area = pa.cross(pb).length();
    let kept = face_area - loss;
    let c = ((pa + pb) * (face_area / 2.) - moment) * kept.recip();
    Mass {
        volume: kept * rail.length(),
        area: 2. * kept / axis.z.abs()
            + (2. * (la + lb) - 2. * setback + replacement) * rail.length(),
        centroid: c - axis * (c.z / axis.z) + rail * 0.5,
    }
}

// A perimeter rolls or bevels the entire top rim. The surviving horizontal
// section at compression δ is (w−2δ)(d−2δ). These are the elementary
// integrals of δ, δ², zδ, and zδ² over the top band.
pub(super) fn top_rim(w: f64, d: f64, h: f64, r: f64, roll: bool) -> Mass {
    let z0 = h - r;
    let (i1, i2, j1, j2, band) = if roll {
        let i1 = r * r * (1. - PI / 4.);
        let i2 = r.powi(3) * (5. / 3. - PI / 2.);
        (
            i1,
            i2,
            z0 * i1 + r.powi(3) / 6.,
            z0 * i2 + r.powi(4) / 12.,
            PI * r * (w + d) - 8. * r * r * (FRAC_PI_2 - 1.),
        )
    } else {
        let i1 = r * r / 2.;
        let i2 = r.powi(3) / 3.;
        (
            i1,
            i2,
            z0 * i1 + r.powi(3) / 3.,
            z0 * i2 + r.powi(4) / 4.,
            2_f64.sqrt() * (2. * r * (w + d) - 4. * r * r),
        )
    };
    let base = w * d;
    let vol = base * h - 2. * (w + d) * i1 + 4. * i2;
    let mz = base * h * h / 2. - 2. * (w + d) * j1 + 4. * j2;
    Mass {
        volume: vol,
        area: base + (w - 2. * r) * (d - 2. * r) + 2. * (w + d) * z0 + band,
        centroid: Vec3::new(w / 2., d / 2., mz / vol),
    }
}

// Partition space by x=r, y=r, z=r. The low corner cube becomes a
// sphere octant; its three low-coordinate extensions become quarter disks.
// The 4 other cells (at least two high coordinates) remain unchanged.
pub(super) fn spherical_corner(dim: [f64; 3], r: f64) -> Mass {
    let as_vec = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
    let mut volume = dim.iter().product::<f64>();
    let mut moment = as_vec(dim) * (volume / 2.);
    let octant = PI * r.powi(3) / 6.;
    let all = Vec3::new(1., 1., 1.);
    moment = moment - all * (r.powi(4) / 2.) + all * (5. * r * octant / 8.);
    volume += octant - r.powi(3);
    let mut area = PI * r * r / 2.;
    for i in 0..3 {
        let len = dim[i] - r;
        let before = r * r * len;
        let after = PI * before / 4.;
        let mut cb = [r / 2.; 3];
        let mut ca = [r * (1. - 4. / (3. * PI)); 3];
        cb[i] = (dim[i] + r) / 2.;
        ca[i] = cb[i];
        moment = moment - as_vec(cb) * before + as_vec(ca) * after;
        volume += after - before;
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        // Origin plane, opposing cut cap, and quarter-cylindrical wall.
        area += (dim[j] - r) * (dim[k] - r);
        area += dim[j] * dim[k] - r * r * (1. - PI / 4.);
        area += FRAC_PI_2 * r * len;
    }
    Mass {
        volume,
        area,
        centroid: moment * volume.recip(),
    }
}

fn simpson(f: impl Fn(f64) -> f64, end: f64, n: usize) -> f64 {
    let h = end / n as f64;
    let mut sum = f(0.) + f(end);
    for i in 1..n {
        sum += f(h * i as f64) * if i % 2 == 0 { 2. } else { 4. };
    }
    sum * h / 3.
}

// Independent variable-radius model: at every perpendicular station the
// removed cross section is a square minus a quarter disk. Only the lateral
// area requires quadrature; all lost volume and first moments are polynomial.
pub(super) fn variable(w: f64, d: f64, h: f64, r0: f64, r1: f64) -> Mass {
    let dr = r1 - r0;
    let i_r = h * (r0 + r1) / 2.;
    let i_r2 = h * (r0 * r0 + r0 * r1 + r1 * r1) / 3.;
    let i_r3 = h * (r0 + r1) * (r0 * r0 + r1 * r1) / 4.;
    let i_zr2 = h * h * (r0 * r0 / 2. + 2. * r0 * dr / 3. + dr * dr / 4.);
    let loss = 1. - PI / 4.;
    let center_loss = (5. / 6. - PI / 4.) * i_r3;
    let differential = |a: f64| (1. + ((dr / h) * (a.sin() + a.cos() - 1.)).powi(2)).sqrt();
    let a = simpson(differential, FRAC_PI_2, 256);
    let b = simpson(differential, FRAC_PI_2, 512);
    assert!(
        (a - b).abs() < 1e-10,
        "independent wall quadrature did not converge"
    );
    let plain = w * d * h;
    let v = plain - loss * i_r2;
    Mass {
        volume: v,
        area: 2. * (w * d + w * h + d * h) - loss * (r0 * r0 + r1 * r1) - 2. * i_r + i_r * b,
        centroid: Vec3::new(
            (plain * w / 2. - center_loss) / v,
            (plain * d / 2. - center_loss) / v,
            (plain * h / 2. - loss * i_zr2) / v,
        ),
    }
}

#[derive(Clone, Copy)]
struct Support(Vec3, f64);

pub(super) fn chamfer_star(dim: [f64; 3], setbacks: [f64; 3], miter: bool) -> Mass {
    let basis = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let mut planes = vec![];
    for (e, d) in basis.into_iter().zip(dim) {
        planes.extend([Support(-e, 0.), Support(e, d)]);
    }
    for i in 0..3 {
        let a = basis[(i + 1) % 3] + basis[(i + 2) % 3];
        planes.push(Support(-a, -setbacks[i]));
    }
    if miter {
        assert!(setbacks.iter().all(|&d| d == setbacks[0]));
        planes.push(Support(Vec3::new(-1., -1., -1.), -2. * setbacks[0]));
    }
    // Enumerate true corner vertices from all three-plane intersections.
    // No clipping, assumed triangulation, or kernel topology is reused.
    let tol = 1e-11;
    let mut vertices: Vec<Vec3> = vec![];
    for (i, &Support(u, a)) in planes.iter().enumerate() {
        for (j, &Support(v, b)) in planes.iter().enumerate().skip(i + 1) {
            for &Support(w, c) in &planes[j + 1..] {
                let det = u.dot(v.cross(w));
                if det.abs() <= tol {
                    continue;
                }
                let p = (v.cross(w) * a + w.cross(u) * b + u.cross(v) * c) * det.recip();
                if planes.iter().all(|&Support(n, d)| n.dot(p) <= d + tol)
                    && vertices.iter().all(|q| (*q - p).length() > tol)
                {
                    vertices.push(p);
                }
            }
        }
    }
    let mean =
        |v: &[Vec3]| v.iter().copied().fold(Vec3::zero(), |a, b| a + b) * (v.len() as f64).recip();
    let anchor = mean(&vertices);
    let (mut volume, mut area, mut moment) = (0., 0., Vec3::zero());
    for Support(n, d) in planes {
        let mut ring: Vec<_> = vertices
            .iter()
            .copied()
            .filter(|p| (n.dot(*p) - d).abs() <= tol)
            .collect();
        if ring.len() < 3 {
            continue;
        }
        let c = mean(&ring);
        let guide = if n.z.abs() > 0.5 {
            Vec3::unit_x()
        } else {
            Vec3::unit_z()
        };
        let x = guide.cross(n).normalize();
        let y = n.normalize().cross(x);
        let aim = |p: Vec3| (p - c).dot(y).atan2((p - c).dot(x));
        ring.sort_by(|a, b| aim(*a).total_cmp(&aim(*b)));
        let a = ring[0];
        for w in ring[1..].windows(2) {
            let (b, c) = (w[0], w[1]);
            let cross = (b - a).cross(c - a);
            let v = (a - anchor).dot(cross) / 6.;
            volume += v;
            area += cross.length() / 2.;
            moment = moment + (a + b + c + anchor) * (v / 4.);
        }
    }
    // A separate scalar equal-setback check: the retained portion of the
    // corner d-cube is 1/4 (three pair-sums) or 1/6 (plus true miter).
    if setbacks.iter().all(|&d| d == setbacks[0]) {
        let d = setbacks[0];
        let cube = if miter { 5. / 6. } else { 3. / 4. };
        let trim = d.powi(3) * cube + dim.iter().map(|x| (x - d) * d * d / 2.).sum::<f64>();
        assert!((volume - (dim.iter().product::<f64>() - trim)).abs() < 1e-10);
    }
    Mass {
        volume,
        area,
        centroid: moment * volume.recip(),
    }
}
