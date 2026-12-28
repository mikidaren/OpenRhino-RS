//! Native tensor Bernstein cage deformation of authored control nets.
//! This edits the NURBS poles (not display mesh vertices). Nonlinear cage
//! deformation is a control-net morph, not symbolic composition of the
//! rational geometry with a polynomial field.
use super::{
    control_edit_types::{ControlDirectionV2, ControlEditActionV2},
    extra_surface_ops::wave5_local_surface,
    native_curve_controls::{canonical_control_count, curve_controls, edit_curve},
    native_surface_controls::replace_control_surface,
    wave5_surface_rebuild::elevate_curve,
    BrepBodyV2, BrepV2Error, Curve3D, FaceId,
};
use tomo_geom::Vec3;

type R<T> = Result<T, BrepV2Error>;

fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "cage",
        reason: reason.into(),
    }
}

fn finite(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn bernstein(count: usize, t: f64) -> Vec<f64> {
    let mut b = vec![0.; count];
    b[0] = 1.;
    // Construct the basis from the recurrence, including exact endpoints.
    for degree in 1..count {
        for i in (1..=degree).rev() {
            b[i] = b[i - 1] * t + b[i] * (1. - t);
        }
        b[0] *= 1. - t;
    }
    b
}

struct Cage<'a> {
    min: Vec3,
    max: Vec3,
    counts: [usize; 3],
    offsets: &'a [Vec3],
}

impl<'a> Cage<'a> {
    fn new(min: Vec3, max: Vec3, counts: [usize; 3], offsets: &'a [Vec3]) -> R<Self> {
        if !finite(min)
            || !finite(max)
            || !finite(max - min)
            || min.x > max.x
            || min.y > max.y
            || min.z > max.z
        {
            return Err(invalid("Choose finite ordered cage bounds."));
        }
        let expected = counts.iter().try_fold(1usize, |n, &c| n.checked_mul(c));
        if counts.iter().any(|&c| c < 2)
            || expected != Some(offsets.len())
            || offsets.iter().any(|&d| !finite(d))
        {
            return Err(invalid(
                "Supply at least two cage controls per axis and a finite offset per control.",
            ));
        }
        Ok(Self {
            min,
            max,
            counts,
            offsets,
        })
    }

    fn parameters(&self, point: Vec3) -> Option<[f64; 3]> {
        let coordinate = |p: f64, lo: f64, hi: f64| {
            if hi == lo {
                // Flat planar cages continue to work; their normal axis
                // is parametrized at the lattice midpoint.
                return ((p - lo).abs() <= 1e-9).then_some(0.5);
            }
            let t = (p - lo) / (hi - lo);
            (0.0..=1.0).contains(&t).then_some(t)
        };
        Some([
            coordinate(point.x, self.min.x, self.max.x)?,
            coordinate(point.y, self.min.y, self.max.y)?,
            coordinate(point.z, self.min.z, self.max.z)?,
        ])
    }

    fn index(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.counts[0] * (j + self.counts[1] * k)
    }

    fn displacement(&self, point: Vec3) -> Vec3 {
        let Some([u, v, w]) = self.parameters(point) else {
            return Vec3::zero();
        };
        let [nx, ny, nz] = self.counts;
        let (bx, by, bz) = (bernstein(nx, u), bernstein(ny, v), bernstein(nz, w));
        let mut d = Vec3::zero();
        for (k, &z) in bz.iter().enumerate() {
            for (j, &y) in by.iter().enumerate() {
                for (i, &x) in bx.iter().enumerate() {
                    d = d + self.offsets[self.index(i, j, k)] * (x * y * z);
                }
            }
        }
        d
    }

    fn deform(&self, point: Vec3) -> Vec3 {
        point + self.displacement(point)
    }

    fn affine(&self) -> bool {
        let [nx, ny, nz] = self.counts;
        let base = self.offsets[0];
        let x = self.offsets[self.index(nx - 1, 0, 0)] - base;
        let y = self.offsets[self.index(0, ny - 1, 0)] - base;
        let z = self.offsets[self.index(0, 0, nz - 1)] - base;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let d = self.offsets[self.index(i, j, k)];
                    let predicted = base
                        + x * (i as f64 / (nx - 1) as f64)
                        + y * (j as f64 / (ny - 1) as f64)
                        + z * (k as f64 / (nz - 1) as f64);
                    let scale = d
                        .length()
                        .max(base.length())
                        .max(x.length())
                        .max(y.length())
                        .max(z.length());
                    if (d - predicted).length() > 64. * f64::EPSILON * scale {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn refine_degree(&self) -> usize {
        // Native exact elevation supplies enough interior poles for
        // ordinary trilinear and tricubic lattices, without sampling or fitting.
        self.counts
            .iter()
            .copied()
            .max()
            .unwrap()
            .saturating_sub(1)
            .clamp(3, 32)
    }

    fn zero(&self) -> bool {
        self.offsets.iter().all(|d| *d == Vec3::zero())
    }
}

pub(super) fn cage_curve(
    input: &Curve3D,
    min: Vec3,
    max: Vec3,
    counts: [usize; 3],
    offsets: &[Vec3],
) -> R<Curve3D> {
    let cage = Cage::new(min, max, counts, offsets)?;
    if cage.zero() {
        return Ok(input.clone());
    }
    let affine = cage.affine();
    if let Curve3D::Line { start, end } = input {
        if affine && cage.parameters(*start).is_some() && cage.parameters(*end).is_some() {
            let (a, b) = (cage.deform(*start), cage.deform(*end));
            if !finite(a) || !finite(b) || a == b {
                return Err(invalid("Cage collapses the line."));
            }
            return Ok(Curve3D::Line { start: a, end: b });
        }
    }
    let source = curve_controls(input)?;
    let needs_refinement = !affine
        || !source
            .control_points
            .iter()
            .all(|p| cage.parameters(p.pos).is_some());
    let (a, _) = source.domain();
    let periodic = source.closed
        && canonical_control_count(&source) < source.control_points.len()
        && !source.knots[..=source.degree].iter().all(|&u| u == a);
    let mut out = source.clone();
    if needs_refinement {
        if periodic {
            // Preserve the actual native periodic knot sequence and trailing
            // pole aliases. Add exact cyclic knots only when the independent
            // net is too sparse to respond to the cage interior.
            while canonical_control_count(&out) <= cage.refine_degree() {
                let prior_count = canonical_control_count(&out);
                let (a, b) = out.domain();
                let span = out
                    .knots
                    .windows(2)
                    .filter(|w| w[0] >= a && w[1] <= b)
                    .max_by(|x, y| (x[1] - x[0]).total_cmp(&(y[1] - y[0])))
                    .ok_or_else(|| invalid("Periodic cage requires a finite active knot span."))?;
                let fraction = ((span[0] - a) + (span[1] - span[0]) * 0.5) / (b - a);
                let input = Curve3D::NurbsCurve { curve: out };
                let edited = edit_curve(
                    &input,
                    &ControlEditActionV2::Insert {
                        direction: ControlDirectionV2::U,
                        parameter: fraction,
                    },
                )?;
                out = curve_controls(&edited)?;
                if canonical_control_count(&out) != prior_count + 1 {
                    return Err(invalid(
                        "Cyclic refinement did not preserve the independent control aliases.",
                    ));
                }
            }
        } else {
            let degree = source.degree.max(cage.refine_degree());
            out = elevate_curve(&source, degree)?;
        }
    }
    let mut changed = false;
    for cp in &mut out.control_points {
        let next = cage.deform(cp.pos);
        changed |= next != cp.pos;
        cp.pos = next;
    }
    if !changed {
        return Ok(input.clone());
    }
    out.validate().map_err(|e| invalid(e.to_string()))?;
    Ok(Curve3D::NurbsCurve { curve: out })
}

pub(super) fn cage_surface(
    body: &BrepBodyV2,
    face: &FaceId,
    min: Vec3,
    max: Vec3,
    counts: [usize; 3],
    offsets: &[Vec3],
) -> R<BrepBodyV2> {
    let cage = Cage::new(min, max, counts, offsets)?;
    let source = wave5_local_surface(body)?;
    if cage.zero() {
        return Ok(body.clone());
    }
    let degree = cage.refine_degree();
    let mut all_inside = true;
    for p in &source.control_points {
        all_inside &= cage
            .parameters(body.placement.world_point(p.pos)?)
            .is_some();
    }
    let mut surface = if cage.affine() && all_inside {
        source.clone()
    } else {
        super::wave5_surface_rebuild::elevate_tensor(
            &source,
            source.degree_u.max(degree),
            source.degree_v.max(degree),
        )?
    };
    let mut changed = false;
    for cp in &mut surface.control_points {
        let world = body.placement.world_point(cp.pos)?;
        let displacement = cage.displacement(world);
        if displacement != Vec3::zero() {
            cp.pos = body.placement.local_point(world + displacement)?;
            changed = true;
        }
    }
    if !changed {
        return Ok(body.clone());
    }
    replace_control_surface(body, face, surface)
}

#[cfg(test)]
#[path = "native_cage_edit_tests.rs"]
mod tests;
