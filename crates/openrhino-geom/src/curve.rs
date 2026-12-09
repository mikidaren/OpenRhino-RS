//! Polylines and parametric curves sampled to point sequences.

use crate::GeomError;
use crate::math::{BoundingBox, Plane, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurveKind {
    Polyline,
    Line,
    Circle,
    Arc,
    Rectangle,
    Polygon,
    Nurbs,
    Helix,
}

/// A curve represented by its sampled points.
///
/// Closed curves do not repeat the first point at the end; the closing
/// segment from the last point back to the first is implicit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub points: Vec<Vec3>,
    pub closed: bool,
    pub kind: CurveKind,
}

/// Drops a duplicated closing point (`first == last`) for closed loops.
pub(crate) fn effective_points(points: &[Vec3], closed: bool) -> Vec<Vec3> {
    if closed && points.len() > 1 {
        let first = points[0];
        let last = points[points.len() - 1];
        if first.distance(last) < 1e-9 {
            return points[..points.len() - 1].to_vec();
        }
    }
    points.to_vec()
}

fn de_boor(knots: &[f64], control: &[Vec3], degree: usize, t: f64) -> Vec3 {
    let n = control.len();
    if n == 0 {
        return Vec3::zero();
    }
    if n == 1 {
        return control[0];
    }
    let degree = degree.min(n - 1);
    let t = t.clamp(0.0, 1.0);

    // Find the span k with knots[k] <= t < knots[k+1], clamped to the
    // valid span range [degree, n - 1].
    let mut span = n - 1;
    for k in degree..n {
        if t < knots[k + 1] {
            span = k;
            break;
        }
    }
    if t >= knots[n] {
        span = n - 1;
    }
    let first = span - degree;
    let mut d: Vec<Vec3> = control[first..=span].to_vec();

    for r in 1..=degree {
        for i in ((first + r)..=span).rev() {
            let j = i - first;
            let alpha_denom = knots[i + degree - r + 1] - knots[i];
            let alpha = if alpha_denom.abs() < f64::EPSILON {
                0.0
            } else {
                (t - knots[i]) / alpha_denom
            };
            d[j] = d[j - 1].scale(1.0 - alpha) + d[j].scale(alpha);
        }
    }
    d[degree]
}

fn clamped_uniform_knots(control_count: usize, degree: usize) -> Vec<f64> {
    let n = control_count;
    let p = degree;
    let mut knots = vec![0.0; n + p + 1];
    // Interior knots: indices p+1 ..= n-1, evenly spaced in (0, 1).
    if n > p + 1 {
        for i in (p + 1)..n {
            knots[i] = (i - p) as f64 / (n - p) as f64;
        }
    }
    // Clamped end: last p+1 knots are 1 (the first p+1 are already 0).
    for i in n..(n + p + 1) {
        knots[i] = 1.0;
    }
    knots
}

fn periodic_cubic_point(control: &[Vec3], segments_position: f64) -> Vec3 {
    let n = control.len() as i64;
    if n == 0 {
        return Vec3::zero();
    }
    if n == 1 {
        return control[0];
    }
    let segment = segments_position.floor();
    let t = segments_position - segment;
    let seg = segment as i64;
    let at = |index: i64| control[((index % n) + n) as usize % (n as usize)];
    let p0 = at(seg - 1);
    let p1 = at(seg);
    let p2 = at(seg + 1);
    let p3 = at(seg + 2);

    let t2 = t * t;
    let t3 = t2 * t;
    let w0 = (1.0 - 3.0 * t + 3.0 * t2 - t3) / 6.0;
    let w1 = (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0;
    let w2 = (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0;
    let w3 = t3 / 6.0;
    p0.scale(w0) + p1.scale(w1) + p2.scale(w2) + p3.scale(w3)
}

impl Curve {
    pub fn line(start: Vec3, end: Vec3) -> Self {
        Self {
            points: vec![start, end],
            closed: false,
            kind: CurveKind::Line,
        }
    }

    pub fn circle(plane: Plane, radius: f64, segments: usize) -> Self {
        let segments = segments.max(3);
        let points = (0..segments)
            .map(|i| {
                let angle = 2.0 * std::f64::consts::PI * i as f64 / segments as f64;
                plane.point_at(radius * angle.cos(), radius * angle.sin())
            })
            .collect();
        Self {
            points,
            closed: true,
            kind: CurveKind::Circle,
        }
    }

    pub fn rectangle(plane: Plane, width: f64, height: f64) -> Self {
        let hw = width * 0.5;
        let hh = height * 0.5;
        let points = vec![
            plane.point_at(-hw, -hh),
            plane.point_at(hw, -hh),
            plane.point_at(hw, hh),
            plane.point_at(-hw, hh),
        ];
        Self {
            points,
            closed: true,
            kind: CurveKind::Rectangle,
        }
    }

    pub fn polygon(plane: Plane, radius: f64, sides: usize) -> Self {
        let sides = sides.max(3);
        let points = (0..sides)
            .map(|i| {
                let angle = 2.0 * std::f64::consts::PI * i as f64 / sides as f64;
                plane.point_at(radius * angle.cos(), radius * angle.sin())
            })
            .collect();
        Self {
            points,
            closed: true,
            kind: CurveKind::Polygon,
        }
    }

    pub fn arc(plane: Plane, radius: f64, start_deg: f64, end_deg: f64, segments: usize) -> Self {
        let segments = segments.max(1);
        let points = (0..=segments)
            .map(|i| {
                let t = i as f64 / segments as f64;
                let angle = (start_deg + (end_deg - start_deg) * t).to_radians();
                plane.point_at(radius * angle.cos(), radius * angle.sin())
            })
            .collect();
        Self {
            points,
            closed: false,
            kind: CurveKind::Arc,
        }
    }

    pub fn helix(origin: Vec3, radius: f64, height: f64, turns: f64, segments: usize) -> Self {
        let segments = segments.max(1);
        let points = (0..=segments)
            .map(|i| {
                let t = i as f64 / segments as f64;
                let angle = t * turns * 2.0 * std::f64::consts::PI;
                Vec3::new(
                    origin.x + radius * angle.cos(),
                    origin.y + radius * angle.sin(),
                    origin.z + height * t,
                )
            })
            .collect();
        Self {
            points,
            closed: false,
            kind: CurveKind::Helix,
        }
    }

    /// Samples a B-spline through `control_points`.
    ///
    /// Open curves use a clamped uniform B-spline evaluated with the
    /// De Boor algorithm (cubic whenever at least four control points
    /// are given, lower degree for fewer). The sampled curve starts
    /// exactly at the first control point and ends at the last.
    /// Closed curves use a periodic uniform cubic B-spline.
    pub fn nurbs_cubic(control_points: &[Vec3], samples: usize, closed: bool) -> Self {
        if control_points.is_empty() || samples == 0 {
            return Self {
                points: Vec::new(),
                closed,
                kind: CurveKind::Nurbs,
            };
        }
        if control_points.len() == 1 {
            return Self {
                points: vec![control_points[0]; samples],
                closed,
                kind: CurveKind::Nurbs,
            };
        }

        let points = if closed && control_points.len() >= 4 {
            // Periodic uniform cubic B-spline over `samples` evenly
            // spaced parameters (no duplicated endpoint).
            let n = control_points.len() as f64;
            (0..samples)
                .map(|i| {
                    let u = i as f64 / samples as f64 * n;
                    periodic_cubic_point(control_points, u)
                })
                .collect()
        } else if closed {
            // Too few control points for a periodic cubic segment ring:
            // fall back to the clamped spline sampled as a loop.
            let degree = (control_points.len() - 1).min(3);
            let knots = clamped_uniform_knots(control_points.len(), degree);
            (0..samples)
                .map(|i| {
                    let t = i as f64 / samples as f64;
                    de_boor(&knots, control_points, degree, t)
                })
                .collect()
        } else {
            let degree = (control_points.len() - 1).min(3);
            let knots = clamped_uniform_knots(control_points.len(), degree);
            if samples == 1 {
                vec![de_boor(&knots, control_points, degree, 0.0)]
            } else {
                (0..samples)
                    .map(|i| {
                        let t = i as f64 / (samples - 1) as f64;
                        de_boor(&knots, control_points, degree, t)
                    })
                    .collect()
            }
        };

        Self {
            points,
            closed,
            kind: CurveKind::Nurbs,
        }
    }

    /// Builds a polyline through arbitrary 3D `points`. For closed
    /// polylines a duplicated final point equal to the first is
    /// dropped, matching the curve representation used elsewhere.
    pub fn from_polyline(points: Vec<Vec3>, closed: bool) -> Self {
        Self {
            points: effective_points(&points, closed),
            closed,
            kind: CurveKind::Polyline,
        }
    }

    /// Samples the exact De Boor cubic NURBS evaluator through
    /// arbitrary 3D control points (see [`Curve::nurbs_cubic`]).
    pub fn nurbs_from_points(
        control_points: Vec<Vec3>,
        closed: bool,
        samples: usize,
    ) -> Result<Self, GeomError> {
        if control_points.is_empty() {
            return Err(GeomError::InvalidGeometry(
                "nurbs control points must not be empty".to_string(),
            ));
        }
        if samples == 0 {
            return Err(GeomError::InvalidGeometry(
                "nurbs samples must be positive".to_string(),
            ));
        }
        if control_points
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
        {
            return Err(GeomError::InvalidGeometry(
                "nurbs control points must be finite".to_string(),
            ));
        }
        Ok(Self::nurbs_cubic(&control_points, samples, closed))
    }

    /// Builds an arc of `radius` from `start_deg` to `end_deg` in any
    /// 3D `plane`, e.g. a vertical XZ/YZ facade plane obtained via
    /// [`Plane::from_origin_normal`].
    pub fn arc_on_plane(
        plane: Plane,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
        segments: usize,
    ) -> Result<Self, GeomError> {
        if !radius.is_finite() || radius <= 0.0 {
            return Err(GeomError::InvalidGeometry(
                "arc radius must be positive and finite".to_string(),
            ));
        }
        if !start_deg.is_finite() || !end_deg.is_finite() {
            return Err(GeomError::InvalidGeometry(
                "arc angles must be finite".to_string(),
            ));
        }
        if segments == 0 {
            return Err(GeomError::InvalidGeometry(
                "arc segments must be positive".to_string(),
            ));
        }
        Ok(Self::arc(plane, radius, start_deg, end_deg, segments))
    }

    /// Builds a full circle of `radius` in any 3D `plane`.
    pub fn circle_on_plane(
        plane: Plane,
        radius: f64,
        segments: usize,
    ) -> Result<Self, GeomError> {
        if !radius.is_finite() || radius <= 0.0 {
            return Err(GeomError::InvalidGeometry(
                "circle radius must be positive and finite".to_string(),
            ));
        }
        if segments < 3 {
            return Err(GeomError::InvalidGeometry(
                "circle segments must be at least 3".to_string(),
            ));
        }
        Ok(Self::circle(plane, radius, segments))
    }

    /// Builds a `width` by `depth` rectangle centred on any 3D `plane`.
    pub fn rectangle_on_plane(
        plane: Plane,
        width: f64,
        depth: f64,
    ) -> Result<Self, GeomError> {
        if !width.is_finite() || width <= 0.0 || !depth.is_finite() || depth <= 0.0 {
            return Err(GeomError::InvalidGeometry(
                "rectangle width and depth must be positive and finite".to_string(),
            ));
        }
        Ok(Self::rectangle(plane, width, depth))
    }

    /// Polyline segments `(from, to)` of the sampled curve, including
    /// the closing segment for closed curves.
    fn segments(&self) -> Vec<(Vec3, Vec3)> {
        let pts = effective_points(&self.points, self.closed);
        if pts.len() < 2 {
            return Vec::new();
        }
        let mut segs: Vec<(Vec3, Vec3)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
        if self.closed && pts.len() >= 3 {
            segs.push((pts[pts.len() - 1], pts[0]));
        }
        segs
    }

    pub fn length(&self) -> f64 {
        self.segments().iter().map(|(a, b)| a.distance(*b)).sum()
    }

    /// Resamples the curve by arc length to `count` points. Closed
    /// curves produce `count` loop points without a duplicated end;
    /// open curves include both endpoints.
    pub fn sample(&self, count: usize) -> Vec<Vec3> {
        let pts = effective_points(&self.points, self.closed);
        if pts.is_empty() || count == 0 {
            return Vec::new();
        }
        if count == 1 || pts.len() == 1 {
            return vec![pts[0]; count];
        }

        let segs = self.segments();
        let total: f64 = segs.iter().map(|(a, b)| a.distance(*b)).sum();
        if total <= f64::EPSILON {
            return vec![pts[0]; count];
        }

        let mut starts: Vec<f64> = Vec::with_capacity(segs.len());
        let mut acc = 0.0;
        for (a, b) in &segs {
            starts.push(acc);
            acc += a.distance(*b);
        }

        (0..count)
            .map(|i| {
                let target = if self.closed {
                    total * i as f64 / count as f64
                } else {
                    total * i as f64 / (count - 1) as f64
                };
                // Find the segment containing `target`.
                let mut s = segs.len() - 1;
                for (idx, (a, b)) in segs.iter().enumerate() {
                    let seg_len = a.distance(*b);
                    if target <= starts[idx] + seg_len || idx == segs.len() - 1 {
                        s = idx;
                        break;
                    }
                }
                let (a, b) = segs[s];
                let seg_len = a.distance(b);
                if seg_len <= f64::EPSILON {
                    a
                } else {
                    let t = ((target - starts[s]) / seg_len).clamp(0.0, 1.0);
                    a.lerp(b, t)
                }
            })
            .collect()
    }

    pub fn translate(&self, delta: Vec3) -> Self {
        Self {
            points: self.points.iter().map(|p| *p + delta).collect(),
            closed: self.closed,
            kind: self.kind,
        }
    }

    pub fn rotate_z_deg(&self, deg: f64, center: Vec3) -> Self {
        Self {
            points: self
                .points
                .iter()
                .map(|p| (*p - center).rotate_z_deg(deg) + center)
                .collect(),
            closed: self.closed,
            kind: self.kind,
        }
    }

    /// Rotates every curve point around the arbitrary axis through
    /// `origin` along `axis` by `angle_deg` degrees (Rodrigues'
    /// formula; a degenerate axis leaves the curve unchanged).
    pub fn rotate_axis(&self, origin: Vec3, axis: Vec3, angle_deg: f64) -> Self {
        let radians = angle_deg.to_radians();
        Self {
            points: self
                .points
                .iter()
                .map(|p| origin + (*p - origin).rotate_axis(axis, radians))
                .collect(),
            closed: self.closed,
            kind: self.kind,
        }
    }

    pub fn scale(&self, factors: Vec3, center: Vec3) -> Self {
        Self {
            points: self
                .points
                .iter()
                .map(|p| {
                    let d = *p - center;
                    center + Vec3::new(d.x * factors.x, d.y * factors.y, d.z * factors.z)
                })
                .collect(),
            closed: self.closed,
            kind: self.kind,
        }
    }

    pub fn centroid(&self) -> Vec3 {
        let pts = effective_points(&self.points, self.closed);
        if pts.is_empty() {
            return Vec3::zero();
        }
        let sum = pts.iter().fold(Vec3::zero(), |acc, p| acc + *p);
        sum.scale(1.0 / pts.len() as f64)
    }

    pub fn bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::empty();
        for p in &self.points {
            bbox.expand(*p);
        }
        bbox
    }
}
