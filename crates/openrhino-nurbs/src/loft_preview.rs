//! Curve preparation and adaptive display meshing for a lofted surface.
use openrhino_geom::{Curve, CurveKind, TriMesh, Vec3};

use crate::{NurbsCurve, NurbsError, NurbsResult, NurbsSurface};

const MAX_SECTIONS: usize = 32;
const MAX_PROFILE_POINTS: usize = 512;
const MAX_AXIS_STEPS: usize = 384;

fn invalid(message: &str) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn center(points: &[Vec3]) -> Vec3 {
    points
        .iter()
        .copied()
        .fold(Vec3::zero(), Vec3::add)
        .scale(1.0 / points.len() as f64)
}

fn align(reference: &[Vec3], points: &mut Vec<Vec3>, closed: bool) {
    let n = points.len();
    let center_a = center(reference);
    let center_b = center(points);
    let mut best = (f64::INFINITY, 0, false);
    for reverse in [false, true] {
        let shifts = if closed { n } else { 1 };
        for shift in 0..shifts {
            let error = reference
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let j = if reverse { n - 1 - i } else { i };
                    let delta = a.sub(center_a).sub(points[(j + shift) % n].sub(center_b));
                    delta.dot(delta)
                })
                .sum::<f64>();
            if error < best.0 {
                best = (error, shift, reverse);
            }
        }
    }
    if best.2 {
        points.reverse();
    }
    points.rotate_left(best.1);
}

pub struct LoftPreview {
    pub surface: NurbsSurface,
    pub closed_sections: bool,
}

impl LoftPreview {
    /// Optionally fit periodic cubic curves through sampled folded facades.
    /// Leave this off when polyline corners must remain sharp.
    pub fn from_sections(
        curves: &[Curve],
        smooth_sections: bool,
        auto_align: bool,
    ) -> NurbsResult<Self> {
        if !(2..=MAX_SECTIONS).contains(&curves.len()) {
            return Err(invalid("loft needs between two and 32 sections"));
        }
        let closed = curves[0].closed;
        let min_points = if closed { 3 } else { 2 };
        let mut profiles = Vec::with_capacity(curves.len());
        for curve in curves {
            if curve.closed != closed {
                return Err(invalid("loft sections must be all open or all closed"));
            }
            if curve.points.len() > MAX_PROFILE_POINTS + 1 {
                return Err(invalid(
                    "loft sections may have at most 512 distinct sample points",
                ));
            }
            if curve
                .points
                .iter()
                .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
            {
                return Err(invalid("loft section coordinates must be finite"));
            }
            let mut points = curve.points.clone();
            points.dedup_by(|a, b| a.distance(*b) <= 1e-10);
            if closed && points.len() > 1 && points[0].distance(points[points.len() - 1]) <= 1e-10 {
                points.pop();
            }
            if !(min_points..=MAX_PROFILE_POINTS).contains(&points.len()) {
                return Err(invalid(
                    "loft section has too few distinct points or exceeds 512 samples",
                ));
            }
            profiles.push(Curve {
                points,
                ..curve.clone()
            });
        }
        // Periodic curves share a knot vector at equal sample counts. Keep
        // the supplied parameter correspondence whenever counts already match.
        if auto_align || (closed && smooth_sections) {
            let count = profiles
                .iter()
                .map(|profile| profile.points.len())
                .max()
                .unwrap();
            for profile in &mut profiles {
                if profile.points.len() != count {
                    profile.points = profile.sample(count);
                }
            }
        }
        if auto_align {
            for i in 1..profiles.len() {
                let (before, after) = profiles.split_at_mut(i);
                align(&before[i - 1].points, &mut after[0].points, closed);
            }
        }
        let sections: Vec<NurbsCurve> = profiles
            .iter()
            .map(|curve| {
                if smooth_sections
                    || matches!(
                        curve.kind,
                        CurveKind::Nurbs | CurveKind::Circle | CurveKind::Arc | CurveKind::Helix
                    )
                {
                    NurbsCurve::interpolate_cubic(&curve.points, closed)
                } else {
                    NurbsCurve::polyline(&curve.points, closed)
                }
            })
            .collect::<NurbsResult<_>>()?;

        Ok(Self {
            surface: NurbsSurface::loft(&sections),
            closed_sections: closed,
        })
    }

    /// Sample a curve directly on the same UV surface used by the mesh.
    pub fn iso_curve(&self, along_u: bool, parameter: f64, samples: usize) -> Curve {
        let s = &self.surface;
        let (u0, u1) = s.domain_u();
        let (v0, v1) = s.domain_v();
        let fixed = parameter.clamp(0.0, 1.0);
        let samples = samples.clamp(2, MAX_AXIS_STEPS);
        let closed = along_u && self.closed_sections;
        let count = if closed { samples } else { samples + 1 };
        let points = (0..count)
            .map(|index| {
                let t = index as f64 / samples as f64;
                let (u, v) = if along_u { (t, fixed) } else { (fixed, t) };
                s.evaluate(u0 + (u1 - u0) * u, v0 + (v1 - v0) * v)
            })
            .collect();
        Curve {
            points,
            closed,
            kind: CurveKind::Nurbs,
        }
    }

    /// Split at surface knots first so intentional creases are respected.
    /// Refine the conforming grid with midpoint error and normal angle tests.
    pub fn tessellate(&self, u_steps: usize, v_steps: usize, chord_error: f64) -> TriMesh {
        let s = &self.surface;
        let mut u = axis(s.domain_u(), &s.knots_u, u_steps);
        let mut v = axis(s.domain_v(), &s.knots_v, v_steps);
        let tolerance = chord_error.max(1e-7);
        for _ in 0..4 {
            let next_u = refine(s, &u, &v, true, tolerance);
            let next_v = refine(s, &v, &u, false, tolerance);
            if next_u.len() == u.len() && next_v.len() == v.len() {
                break;
            }
            u = next_u;
            v = next_v;
        }

        let mut mesh = TriMesh::new("NURBS Loft");
        // At a full-multiplicity interior knot, duplicate the row or column
        // for the two one-sided normals. Smooth spans share their vertices.
        let u_grid = grid_axis(&u, &s.knots_u, s.degree_u);
        let v_grid = grid_axis(&v, &s.knots_v, s.degree_v);
        let stride = v_grid.samples.len();
        for &(value_u, normal_u) in &u_grid.samples {
            for &(value_v, normal_v) in &v_grid.samples {
                mesh.add_vertex(s.evaluate(value_u, value_v));
                mesh.normals.push(s.normal(normal_u, normal_v).to_f32());
            }
        }
        let at = |i, j| (i * stride + j) as u32;
        for &(i0, i1) in &u_grid.spans {
            for &(j0, j1) in &v_grid.spans {
                mesh.add_triangle_indices(at(i0, j0), at(i1, j0), at(i1, j1));
                mesh.add_triangle_indices(at(i0, j0), at(i1, j1), at(i0, j1));
            }
        }
        for &(i0, i1) in &u_grid.spans {
            for j in [0, stride - 1] {
                mesh.add_edge(
                    Vec3::from_f32(mesh.positions[at(i0, j) as usize]),
                    Vec3::from_f32(mesh.positions[at(i1, j) as usize]),
                );
            }
        }
        if !self.closed_sections {
            for &(j0, j1) in &v_grid.spans {
                for i in [0, u_grid.samples.len() - 1] {
                    mesh.add_edge(
                        Vec3::from_f32(mesh.positions[at(i, j0) as usize]),
                        Vec3::from_f32(mesh.positions[at(i, j1) as usize]),
                    );
                }
            }
        }
        mesh
    }
}

struct GridAxis {
    samples: Vec<(f64, f64)>,
    spans: Vec<(usize, usize)>,
}

fn grid_axis(parameters: &[f64], knots: &[f64], degree: usize) -> GridAxis {
    let mut grid = GridAxis {
        samples: vec![(parameters[0], parameters[0])],
        spans: Vec::with_capacity(parameters.len() - 1),
    };
    for (i, pair) in parameters.windows(2).enumerate() {
        let t = pair[1];
        let sharp = i + 2 < parameters.len()
            && knots.iter().filter(|k| (**k - t).abs() <= 1e-10).count() >= degree;
        let start = grid.samples.len() - 1;
        grid.samples
            .push((t, if sharp { t - (t - pair[0]) * 1e-6 } else { t }));
        grid.spans.push((start, start + 1));
        if sharp {
            grid.samples.push((t, t + (parameters[i + 2] - t) * 1e-6));
        }
    }
    grid
}

fn axis((lo, hi): (f64, f64), knots: &[f64], steps: usize) -> Vec<f64> {
    let steps = steps.clamp(2, MAX_AXIS_STEPS);
    // Keep knot cuts even if that exceeds the ordinary refinement budget.
    let mut samples: Vec<f64> = (0..=steps)
        .map(|i| lo + (hi - lo) * i as f64 / steps as f64)
        .collect();
    samples.extend(knots.iter().copied().filter(|k| lo < *k && *k < hi));
    samples.sort_by(f64::total_cmp);
    samples.dedup_by(|a, b| (*a - *b).abs() <= 1e-10);
    samples
}

fn refine(
    s: &NurbsSurface,
    axis: &[f64],
    across: &[f64],
    along_u: bool,
    tolerance: f64,
) -> Vec<f64> {
    let mut available = (MAX_AXIS_STEPS + 1).saturating_sub(axis.len());
    if available == 0 {
        return axis.to_vec();
    }
    // Up to nine cross stations cover both borders and the interior.
    let stations: Vec<f64> = (0..=8)
        .map(|i| across[i * (across.len() - 1) / 8])
        .collect();
    let uv = |t, fixed| if along_u { (t, fixed) } else { (fixed, t) };
    let mut result = Vec::with_capacity(axis.len() * 2);
    result.push(axis[0]);
    for pair in axis.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let mid = (a + b) * 0.5;
        if available > 0
            && stations.iter().any(|&t| {
                let (u0, v0) = uv(a, t);
                let (u1, v1) = uv(b, t);
                let (um, vm) = uv(mid, t);
                let chord = s.evaluate(u0, v0).lerp(s.evaluate(u1, v1), 0.5);
                // Probe inside each span so a deliberate crease does not cause
                // repeated subdivisions on the smooth side of a knot.
                let (ua, va) = uv(a + (b - a) * 0.05, t);
                let (ub, vb) = uv(b - (b - a) * 0.05, t);
                s.evaluate(um, vm).distance(chord) > tolerance
                    || s.normal(ua, va).dot(s.normal(ub, vb)) < 0.985
            })
        {
            result.push(mid);
            available -= 1;
        }
        result.push(b);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_loft_interpolates_sections_and_matches_closed_seam_normals() {
        let rings: Vec<Curve> = [7.0, 13.0, 8.0, 12.0]
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                Curve::circle(
                    openrhino_geom::Plane::from_origin_normal(
                        Vec3::new(0.5 * i as f64, 0.0, 15.0 * i as f64),
                        Vec3::new(0.0, 0.0, 1.0),
                    ),
                    r,
                    24,
                )
            })
            .collect();
        let loft = LoftPreview::from_sections(&rings, true, true).unwrap();
        let s = &loft.surface;
        for (i, ring) in rings.iter().enumerate() {
            for (j, point) in ring.points.iter().take(24).enumerate() {
                assert!(s.evaluate(j as f64 / 24.0, i as f64 / 3.0).distance(*point) < 1e-8);
            }
        }
        for v in [0.08, 0.33, 0.54, 0.86] {
            assert!(s.evaluate(0.0, v).distance(s.evaluate(1.0, v)) < 1e-8);
            assert!(s.normal(0.0, v).dot(s.normal(1.0, v)) > 0.999_999);
        }
        let mesh = loft.tessellate(8, 8, 0.02);
        assert!(mesh.positions.len() > 81);
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        for uv in [0.25, 0.5, 0.75] {
            let curve = loft.iso_curve(true, uv, 48);
            assert!(curve.closed);
            assert!(curve.points[12].distance(s.evaluate(0.25, uv)) < 1e-8);
        }
    }

    #[test]
    fn an_intentional_polyline_corner_has_two_normals() {
        let square = |z| Curve {
            points: vec![
                Vec3::new(0.0, 0.0, z),
                Vec3::new(1.0, 0.0, z),
                Vec3::new(1.0, 1.0, z),
                Vec3::new(0.0, 1.0, z),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        };
        let mesh = LoftPreview::from_sections(&[square(0.0), square(2.0)], false, false)
            .unwrap()
            .tessellate(4, 4, 0.02);
        let corner: Vec<_> = mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .filter_map(|(p, n)| (*p == [1.0, 0.0, 1.0]).then_some(Vec3::from_f32(*n)))
            .collect();
        assert!(corner
            .iter()
            .any(|a| corner.iter().any(|b| a.dot(*b).abs() < 1e-5)));
    }

    #[test]
    fn rejects_mixed_profiles() {
        let closed = Curve::circle(openrhino_geom::Plane::xy(), 2.0, 20);
        let mut open = closed.clone();
        open.closed = false;
        assert!(LoftPreview::from_sections(&[closed, open], true, false).is_err());
    }
}
