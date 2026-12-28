//! Exact rational conic placement for the checked DXF INSERT profile.
use super::*;

const ANGLE_STEP: f64 = std::f64::consts::FRAC_PI_2;
const MAX_CONDITION: f64 = 1e12;

#[derive(Clone, Copy)]
pub(super) struct AffineInsert {
    /// Images of the local unit axes, in root drawing coordinates.
    axes: [Vec3; 3],
    source_base: Vec3,
    placed_base: Vec3,
}

impl AffineInsert {
    pub(super) fn identity() -> Self {
        Self {
            axes: [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()],
            source_base: Vec3::zero(),
            placed_base: Vec3::zero(),
        }
    }

    pub(super) fn insert(
        frame_normal: Vec3,
        position: Vec3,
        block_base: Vec3,
        scale: Vec3,
        degrees: f64,
    ) -> R<Self> {
        let helper = if frame_normal.x.abs() < 1. / 64. && frame_normal.y.abs() < 1. / 64. {
            Vec3::unit_y()
        } else {
            Vec3::unit_z()
        };
        let x =
            normalized(helper.cross(frame_normal)).ok_or(invalid("indeterminate INSERT OCS"))?;
        let y = frame_normal.cross(x);
        let (sin, cos) = match degrees.rem_euclid(360.) {
            0. => (0., 1.),
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            angle => angle.to_radians().sin_cos(),
        };
        let axes = [
            (x * cos + y * sin) * scale.x,
            (x * -sin + y * cos) * scale.y,
            frame_normal * scale.z,
        ];
        let placed_base = x * position.x + y * position.y + frame_normal * position.z;
        let pose = Self {
            axes,
            source_base: block_base,
            placed_base,
        };
        pose.validate()?;
        if components(placed_base).iter().any(|x| !x.is_finite()) {
            return Err(invalid("INSERT base placement overflow"));
        }
        Ok(pose)
    }

    fn validate(self) -> R<()> {
        // Uniformly scale the matrix before evaluating its condition bound.
        // Comparing the column magnitudes and direction determinant separately
        // misses nearly parallel columns of very different lengths.
        let max = self
            .axes
            .iter()
            .flat_map(|p| components(*p))
            .map(f64::abs)
            .fold(0., f64::max);
        if !max.is_finite() || max <= 0. {
            return Err(invalid("singular or ill-conditioned INSERT scale"));
        }
        let [x, y, z] = self.axes.map(|p| vector(components(p).map(|a| a / max)));
        let row_norm = (x.x.abs() + y.x.abs() + z.x.abs())
            .max(x.y.abs() + y.y.abs() + z.y.abs())
            .max(x.z.abs() + y.z.abs() + z.z.abs());
        let [i, j, k] = [y.cross(z), z.cross(x), x.cross(y)];
        let adjugate_norm = [i, j, k]
            .into_iter()
            .map(|p| components(p).map(f64::abs).into_iter().sum::<f64>())
            .fold(0., f64::max);
        let det = x.dot(i).abs();
        if det <= 0. || !det.is_finite() || (row_norm * adjugate_norm) / det > MAX_CONDITION {
            return Err(invalid("singular or ill-conditioned composed INSERT"));
        }
        Ok(())
    }

    fn is_unit_permutation(self) -> bool {
        self.axes.iter().all(|p| {
            let c = components(*p);
            c.iter().filter(|a| **a == 0.).count() == 2 && c.iter().any(|a| a.abs() == 1.)
        })
    }

    pub(super) fn direction(self, p: Vec3) -> Vec3 {
        self.axes[0] * p.x + self.axes[1] * p.y + self.axes[2] * p.z
    }

    fn sum(self, a: Vec3, b: Vec3) -> R<Vec3> {
        let sum = a + b;
        if components(sum).iter().any(|x| !x.is_finite()) {
            return Err(invalid("INSERT coordinate overflow"));
        }
        Ok(sum)
    }

    pub(super) fn point(self, p: Vec3) -> R<Vec3> {
        // Subtract the block origin before applying scale or rotation. Folding
        // -M*base into a global translation can destroy low-order offsets.
        let offset = self.sum(p, -self.source_base)?;
        self.sum(self.direction(offset), self.placed_base)
    }

    pub(super) fn compose(self, child: Self) -> R<Self> {
        let pose = Self {
            axes: child.axes.map(|a| self.direction(a)),
            source_base: child.source_base,
            placed_base: self.point(child.placed_base)?,
        };
        pose.validate()?;
        Ok(pose)
    }

    /// Guard geometry-level loss, not bit-perfect addition of source decimals.
    fn check_segment(self, source: Vec3, placed: Vec3) -> R<()> {
        if source == Vec3::zero() {
            return Ok(());
        }
        let wanted = self.direction(source);
        let needed = vector_length(wanted);
        let error = vector_length(placed - wanted);
        if !error.is_finite()
            || !needed.is_finite()
            || needed <= 0.
            || placed == Vec3::zero()
            || error / needed > 1e-8
        {
            return Err(invalid("INSERT placement cannot resolve a source segment"));
        }
        Ok(())
    }

    fn spline(self, mut curve: NurbsCurve) -> R<NurbsCurve> {
        let mut previous = None;
        for cp in &mut curve.control_points {
            let source = cp.pos;
            cp.pos = self.point(source)?;
            if let Some((a, placed_a)) = previous {
                self.check_segment(source - a, cp.pos - placed_a)?;
            }
            previous = Some((source, cp.pos));
        }
        if curve
            .control_points
            .windows(2)
            .all(|p| p[0].pos == p[1].pos)
        {
            return Err(invalid("INSERT collapses spline control polygon"));
        }
        NurbsCurve::new(
            curve.degree,
            curve.knots,
            curve.control_points,
            curve.closed,
        )
        .map_err(|e| ExactCurveError::InvalidSpline(e.to_string()))
    }

    pub(super) fn curve(self, mut c: ExactDxfCurve) -> R<ExactDxfCurve> {
        c.curve = match c.curve {
            Curve3D::Line { start, end } => {
                let a = self.point(start)?;
                let b = self.point(end)?;
                self.check_segment(end - start, b - a)?;
                line(a, b)?.curve
            }
            Curve3D::NurbsCurve { curve } => Curve3D::NurbsCurve {
                curve: self.spline(curve)?,
            },
            conic => {
                let (frame, rx, ry, range, full) = match &conic {
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    } => (*frame, *radius, *radius, *angles, false),
                    Curve3D::Circle { frame, radius } => (*frame, *radius, *radius, c.domain, true),
                    Curve3D::Ellipse {
                        frame,
                        radius_x,
                        radius_y,
                    } => {
                        let span = c.domain.max - c.domain.min;
                        (
                            *frame,
                            *radius_x,
                            *radius_y,
                            c.domain,
                            span == std::f64::consts::TAU,
                        )
                    }
                    _ => return Err(invalid("unsupported affine curve kind")),
                };
                let center = self.point(frame.origin)?;
                if self.is_unit_permutation() {
                    check_conic_resolution(center, rx.min(ry))?;
                    let x = self.direction(frame.x_axis);
                    let y = self.direction(frame.y_axis);
                    // Reflections preserve source traversal, with the resulting right-handed frame.
                    let [a, b, z] = self.axes;
                    let sign = a.cross(b).dot(z).signum();
                    let new_frame =
                        frame_from_parts(center, x, y, self.direction(frame.normal) * sign)?;
                    return Ok(ExactDxfCurve {
                        curve: match conic {
                            Curve3D::Arc { radius, angles, .. } => Curve3D::Arc {
                                frame: new_frame,
                                radius,
                                angles,
                            },
                            Curve3D::Circle { radius, .. } => Curve3D::Circle {
                                frame: new_frame,
                                radius,
                            },
                            Curve3D::Ellipse {
                                radius_x, radius_y, ..
                            } => Curve3D::Ellipse {
                                frame: new_frame,
                                radius_x,
                                radius_y,
                            },
                            _ => return Err(invalid("unsupported affine curve kind")),
                        },
                        domain: c.domain,
                    });
                }
                let u = self.direction(frame.x_axis * rx);
                let v = self.direction(frame.y_axis * ry);
                let curve = placed_conic(center, u, v, range, full)?;
                let (min, max) = curve.domain();
                c.domain = ParameterRange { min, max };
                Curve3D::NurbsCurve { curve }
            }
        };
        Ok(c)
    }
}

fn check_conic_resolution(center: Vec3, shortest: f64) -> R<()> {
    if !shortest.is_finite()
        || shortest <= 0.
        || vector_length(center) * f64::EPSILON > shortest * 1e-6
    {
        return Err(invalid(
            "INSERT conic is not representable at drawing scale",
        ));
    }
    Ok(())
}

/// Affine images of rational quadratic conic arcs remain rational quadratics.
/// Join <= 90 degree spans with double interior knots (exact C0 representation,
/// common tangent at each seam). No tessellation or sampling-based fit.
fn placed_conic(
    center: Vec3,
    u: Vec3,
    v: Vec3,
    range: ParameterRange,
    closed: bool,
) -> R<NurbsCurve> {
    let span = range.max - range.min;
    if !span.is_finite() || span <= 0. || span > std::f64::consts::TAU {
        return Err(invalid("invalid INSERT conic trim"));
    }
    let (ul, vl) = (vector_length(u), vector_length(v));
    let a = normalized(u).ok_or(invalid("collapsed INSERT conic axis"))?;
    let b = normalized(v).ok_or(invalid("collapsed INSERT conic axis"))?;
    // Reject collapse or extreme cancellation after translation, rather than
    // claiming a curve whose Cartesian control polygon cannot represent it.
    let shortest = ul.min(vl) * vector_length(a.cross(b));
    check_conic_resolution(center, shortest)?;
    let count = (span / ANGLE_STEP).ceil() as usize;
    let step = span / count as f64;
    let weight = (step / 2.).cos();
    let point = |t: f64, w: f64| center + (u * t.cos() + v * t.sin()) * (1. / w);
    let first = point(range.min, 1.);
    let mut controls = Vec::with_capacity(2 * count + 1);
    controls.push(ControlPoint::unweighted(first));
    let mut knots = vec![0.; 3];
    for i in 0..count {
        let mid = range.min + (i as f64 + 0.5) * step;
        controls.push(ControlPoint::new(point(mid, weight), weight));
        let t = range.min + (i + 1) as f64 * step;
        let end = if i + 1 == count {
            if closed { first } else { point(range.max, 1.) }
        } else {
            knots.extend([i as f64 + 1.; 2]);
            point(t, 1.)
        };
        controls.push(ControlPoint::unweighted(end));
    }
    if controls.windows(2).any(|p| p[0].pos == p[1].pos) {
        return Err(invalid("INSERT collapses a conic control span"));
    }
    knots.extend([count as f64; 3]);
    NurbsCurve::new(2, knots, controls, closed)
        .map_err(|e| ExactCurveError::InvalidSpline(e.to_string()))
}
