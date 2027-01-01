//! Read-only placement of display samples with original native occurrence factors.
//! No modification or flattening of native definitions or body topology.
use super::bad;
use crate::scene::CliResult;
use tomo_geom::Vec3;

type Matrix = [[f64; 4]; 4];
#[derive(Clone, Debug)]
struct Step {
    matrix: Matrix,
    stretch: f64,
    normal_columns: [Vec3; 3],
    reflected: bool,
}
#[derive(Clone, Debug)]
pub(super) struct OccurrenceTransform {
    steps: Vec<Step>,
    stretch: f64,
    reflected: bool,
}

fn components(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn unit(v: Vec3) -> CliResult<Vec3> {
    let scale = components(v).map(f64::abs).into_iter().fold(0., f64::max);
    if !scale.is_finite() || scale == 0. {
        return Err(bad("occurrence transform collapsed a display normal"));
    }
    let v = Vec3::new(v.x / scale, v.y / scale, v.z / scale);
    let len = v.length();
    if !len.is_finite() || len == 0. {
        return Err(bad("occurrence transform collapsed a display normal"));
    }
    Ok(v * (1. / len))
}

pub(super) fn translation_only(m: &Matrix) -> bool {
    m[3] == [0., 0., 0., 1.]
        && (0..3)
            .all(|a| m[a][3].is_finite() && (0..3).all(|b| m[a][b] == if a == b { 1. } else { 0. }))
}
impl Step {
    fn new(matrix: Matrix) -> CliResult<Self> {
        if matrix[3] != [0., 0., 0., 1.] || matrix.iter().flatten().any(|v| !v.is_finite()) {
            return Err(bad("display occurrence transform is not finite affine"));
        }
        let scale = matrix[..3]
            .iter()
            .flat_map(|r| r[..3].iter())
            .map(|v| v.abs())
            .fold(0., f64::max);
        if scale == 0. {
            return Err(bad("display occurrence transform is singular"));
        }
        let cols: [Vec3; 3] = std::array::from_fn(|i| {
            Vec3::new(
                matrix[0][i] / scale,
                matrix[1][i] / scale,
                matrix[2][i] / scale,
            )
        });
        let [a, b, c] = cols;
        let cofactors = [b.cross(c), c.cross(a), a.cross(b)];
        let det = a.dot(cofactors[0]);
        if !det.is_finite() || det == 0. {
            return Err(bad("display occurrence transform is singular"));
        }
        // Absolute Gram row sums bound the largest singular value squared.
        // With normalized entries <=1, 64 eps covers dot/division/sum rounding.
        let gram = (0..3)
            .map(|i| (0..3).map(|j| cols[i].dot(cols[j]).abs()).sum::<f64>())
            .fold(0., f64::max);
        let stretch = if translation_only(&matrix) {
            1.
        } else {
            (scale * (gram + 64. * f64::EPSILON).sqrt().next_up()).next_up()
        };
        if !stretch.is_finite() || stretch <= 0. {
            return Err(bad("display occurrence stretch is unrepresentable"));
        }
        let reflected = det < 0.;
        // Inverse transpose up to a positive magnitude: sign(det)*cofactor.
        Ok(Self {
            matrix,
            stretch,
            normal_columns: cofactors.map(|v| if reflected { -v } else { v }),
            reflected,
        })
    }
    fn mapped(&self, v: Vec3, point: bool) -> CliResult<(Vec3, f64)> {
        let input = components(v);
        let mut values = [0.; 3];
        let mut error: f64 = 0.;
        for (i, row) in self.matrix[..3].iter().enumerate() {
            let mut total = if point { row[3] } else { 0. };
            for j in 0..3 {
                let p = row[j] * input[j];
                let pe = row[j].mul_add(input[j], -p);
                let sum = total + p;
                let moved = sum - total;
                let ae = (total - (sum - moved)) + (p - moved);
                if !sum.is_finite() || !pe.is_finite() || !ae.is_finite() {
                    return Err(bad("occurrence transform exceeds presentation precision"));
                }
                error = ((error + pe.abs()).next_up() + ae.abs()).next_up();
                total = sum;
            }
            values[i] = total;
        }
        Ok((Vec3::new(values[0], values[1], values[2]), error))
    }
    fn normal(&self, n: Vec3) -> CliResult<Vec3> {
        let [a, b, c] = self.normal_columns;
        unit(a * n.x + b * n.y + c * n.z)
    }
}
impl OccurrenceTransform {
    /// Native factors ordered root to leaf. Do not round an exact matrix product.
    pub(super) fn new(factors: &[Matrix], orientation_reversed: bool) -> CliResult<Self> {
        let mut stretch: f64 = 1.;
        let mut reflected = false;
        let mut steps = Vec::with_capacity(factors.len());
        for &m in factors {
            let step = Step::new(m)?;
            stretch = (stretch * step.stretch).next_up();
            reflected ^= step.reflected;
            steps.push(step);
        }
        if !stretch.is_finite() || stretch <= 0. || reflected != orientation_reversed {
            return Err(bad(
                "display occurrence orientation or stretch is inconsistent",
            ));
        }
        Ok(Self {
            steps,
            stretch,
            reflected,
        })
    }
    pub(super) fn local_tolerance(&self, world: f64) -> CliResult<f64> {
        // Leave world presentation budget for factor and origin arithmetic.
        let local = (world * 0.875 / self.stretch).next_down();
        if local.is_finite() && local > 0. {
            Ok(local)
        } else {
            Err(bad("display occurrence chord tolerance is unrepresentable"))
        }
    }
    fn map(&self, mut p: Vec3, point: bool, world: f64) -> CliResult<Vec3> {
        let mut error: f64 = 0.;
        for step in self.steps.iter().rev() {
            let (next, rounding) = step.mapped(p, point)?;
            error = ((error * step.stretch).next_up() + rounding).next_up();
            p = next;
        }
        if error.is_finite() && error <= world / 64. {
            Ok(p)
        } else {
            Err(bad(
                "occurrence transform cannot retain presentation precision",
            ))
        }
    }
    pub(super) fn point(&self, p: Vec3, world: f64) -> CliResult<Vec3> {
        self.map(p, true, world)
    }
    pub(super) fn vector(&self, v: Vec3, world: f64) -> CliResult<Vec3> {
        self.map(v, false, world)
    }
    pub(super) fn normal(&self, mut n: Vec3) -> CliResult<Vec3> {
        n = unit(n)?;
        for step in self.steps.iter().rev() {
            n = step.normal(n)?;
        }
        Ok(n)
    }
    pub(super) fn reflected(&self) -> bool {
        self.reflected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_rotated_scaled_factors_and_world_chord() {
        let (s, c) = 37_f64.to_radians().sin_cos();
        let root = [
            [0.5 * c, -0.5 * s, 0., 3.],
            [0.5 * s, 0.5 * c, 0., 4.],
            [0., 0., 0.5, 5.],
            [0., 0., 0., 1.],
        ];
        let leaf = [
            [1., 0., 0., 2.],
            [0., 1., 0., -1.],
            [0., 0., 1., 1.],
            [0., 0., 0., 1.],
        ];
        let t = OccurrenceTransform::new(&[root, leaf], false).unwrap();
        assert!(
            t.point(Vec3::new(2., 1., 3.), 0.04)
                .unwrap()
                .distance(Vec3::new(3. + 2. * c, 4. + 2. * s, 7.))
                < 1e-12
        );
        assert!(
            t.vector(Vec3::unit_x(), 0.04)
                .unwrap()
                .distance(Vec3::new(0.5 * c, 0.5 * s, 0.))
                < 1e-12
        );
        assert!(
            t.normal(Vec3::unit_y())
                .unwrap()
                .distance(Vec3::new(-s, c, 0.))
                < 1e-12
        );
        let local = t.local_tolerance(0.04).unwrap();
        assert!(local > 0.06 && local * t.stretch <= 0.04);
        assert!(!t.reflected());
        assert!(translation_only(&leaf) && !translation_only(&root));
    }
    #[test]
    fn reflected_shear_normals_and_real_precision_failure() {
        let m = [
            [2., 0.25, 0., 1.],
            [0., 3., 0., 2.],
            [0.5, 0., -4., 3.],
            [0., 0., 0., 1.],
        ];
        let t = OccurrenceTransform::new(&[m], true).unwrap();
        let u = t.vector(Vec3::unit_x(), 0.04).unwrap();
        let v = t.vector(Vec3::unit_y(), 0.04).unwrap();
        let n = t.normal(Vec3::unit_z()).unwrap();
        assert!(n.dot(u).abs() < 1e-12 && n.dot(v).abs() < 1e-12 && u.cross(v).dot(n) < 0.);
        assert!(t.reflected() && OccurrenceTransform::new(&[m], false).is_err());
        let huge = [
            [1., 0., 0., 1e20],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        let t = OccurrenceTransform::new(&[huge], false).unwrap();
        assert!(t.point(Vec3::unit_x(), 0.04).is_err());
        assert_eq!(t.vector(Vec3::unit_x(), 0.04).unwrap(), Vec3::unit_x());
    }
}
