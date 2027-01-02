//! Resolve the number of exact intervals in Rust, not by guessing from a UI pick count.
use super::*;

use crate::brep::v2::{
    curve_2d::curve_events::{intersect_curves, PairEvents},
    deterministic_curve_angles as angles,
};

#[path = "session_exact_extend_curves.rs"]
mod extend;
pub(in crate::brep::v2::session) use extend::extend_analytic;

#[path = "session_exact_linear_target.rs"]
mod linear_target;
pub(in crate::brep::v2::session) use linear_target::{ordinary_closed_linear, trim_closed_linear, trim_spatial_line};

pub(in crate::brep::v2::session) fn split_curves(
    source: &Curve3D,
    cutters: &[&Curve3D],
    points: &[Vec3],
    chart: KernelLocalPlaneV2,
) -> Result<Vec<Curve3D>> {
    if points.is_empty() && !cutters.is_empty() {
        if let Some(source) = ordinary_closed_linear(source) {
            rigid_plane(chart)?;
            return linear_target::split_closed_linear(source, cutters);
        }
    }
    let legacy = split_charted(source, cutters, points, chart);
    match legacy {
        Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))
            if points.is_empty() && !cutters.is_empty() && matches!(source,Curve3D::Line {..})
                && cutters.iter().all(|c|matches!(c,Curve3D::Line {..})) =>
        {
            rigid_plane(chart)?;
            linear_target::split_spatial_line(source,cutters)
        }
        Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))
            if matches!(source, Curve3D::Arc { .. } | Curve3D::Circle { .. }) =>
        {
            rigid_plane(chart)?;
            split_analytic(source, cutters, points)
        }
        other => other,
    }
}

/// Preserve the historical certified chart results whenever they apply.
fn split_charted(
    source: &Curve3D,
    cutters: &[&Curve3D],
    points: &[Vec3],
    chart: KernelLocalPlaneV2,
) -> Result<Vec<Curve3D>> {
    let chart = Chart::new(chart)?;
    let planar = chart.planar(source)?;
    let coordinates = points
        .iter()
        .copied()
        .map(|p| chart.project(p))
        .collect::<Result<Vec<_>>>()?;
    let cutters = cutters
        .iter()
        .map(|c| chart.planar(c))
        .collect::<Result<Vec<_>>>()?;
    crate::brep::v2::curve_2d::split_extend::split_by_cutters_and_points_2d(
        &planar,
        &cutters,
        &coordinates,
    )?
    .into_iter()
    .map(|p| {
        if p.curves.len() > 1 {
            // Represent an interval crossing the arbitrary circle seam as ONE
            // unwrapped analytic arc in the original chart. Endpoints are exact
            // cardinal angle tokens from the certified cutter operation.
            let Curve3D::Circle { frame, radius } = source else {
                return Err(unsupported("wrapped non-circular interval"));
            };
            let quarter = std::f64::consts::FRAC_PI_2;
            let token = |a: f64| {
                (0..=8)
                    .find(|q| a == *q as f64 * quarter)
                    .ok_or_else(|| unsupported("unknown angular cut token"))
            };
            let start = token(p.from)?;
            let stop = token(p.to)?;
            if stop <= start || stop - start >= 4 {
                return Err(unsupported("invalid wrapped interval"));
            }
            let a = if chart.sense(frame)? == CurveSense2D::Forward {
                start
            } else {
                (4 - stop % 4) % 4
            };
            return Ok(Curve3D::Arc {
                frame: *frame,
                radius: *radius,
                angles: ParameterRange {
                    min: a as f64 * quarter,
                    max: (a + stop - start) as f64 * quarter,
                },
            });
        }
        let components = p
            .curves
            .into_iter()
            .map(ExactCurve2D::from)
            .collect::<Vec<_>>();
        match components.as_slice() {
            [one] => chart.spatial(one.clone()),
            many => chart.coalesce_arcs(many, false)?.ok_or_else(|| {
                unsupported("cannot represent split interval as one analytic curve")
            }),
        }
    })
    .collect()
}

/// Do not chart the source with world axes: solve in its own rigid plane
/// and keep the authored center, basis and radius in every output.
fn split_analytic(source: &Curve3D, cutters: &[&Curve3D], points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let support = CircularSupport::new(source)?;
    let [lo, hi] = support.bounds;
    let frame = support.placement.frame();
    let radius = support.radius;
    let closed = support.closed;
    let mut cuts = Vec::with_capacity(points.len() + 2 * cutters.len());
    for &point in points {
        let local = support.local(point)?;
        if !support.contains(local) {
            return Err(invalid("split point is outside the authored circular support"));
        }
        let phase = support.phase(local)
            .ok_or_else(|| invalid("split point is not inside the finite arc"))?;
        support.check_point(phase, point)?;
        cuts.push(phase);
    }
    for cutter in cutters {
        support.knife_cuts(cutter, &mut cuts)?;
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| *a == *b);
    if closed {
        if cuts.len() < 2 {
            return Err(invalid("a circle split needs two distinct points"));
        }
        let wrap = angles::add_turns(cuts[0], 1.);
        if !(support.at(wrap).distance(support.at(cuts[0])) <= GEOMETRY_TOLERANCE) {
            return Err(unsupported("wrapped split seam cannot be represented at model precision"));
        }
        cuts.push(wrap);
    } else {
        if cuts.is_empty() {
            return Err(invalid("an arc split needs an interior intersection or point"));
        }
        cuts.insert(0, lo);
        cuts.push(hi);
    }
    cuts.windows(2)
        .map(|ends| {
            let arc = Curve3D::Arc {
                frame,
                radius,
                angles: ParameterRange { min: ends[0], max: ends[1] },
            };
            checked_import_curve(&arc)?;
            Ok(arc)
        })
        .collect()
}

pub(in crate::brep::v2::session) fn trim_analytic(
    source: &Curve3D,
    cutters: &[&Curve3D],
    chart: KernelLocalPlaneV2,
    picks: &[[f64; 2]],
    world_picks: &[Vec3],
) -> Result<Vec<Curve3D>> {
    let chart = rigid_plane(chart)?.frame();
    let support = CircularSupport::new(source)?;
    let pieces = split_analytic(source, cutters, &[])?;
    let bounds = |arc: &Curve3D| {
        let Curve3D::Arc { angles, .. } = arc else { unreachable!("circular split interval") };
        [angles.min, angles.max]
    };
    let span = CircularSupport {
        bounds: [bounds(&pieces[0])[0], bounds(pieces.last().unwrap())[1]], closed: false, ..support
    };
    let mut discarded = BTreeSet::new();
    for (i, &[u, v]) in picks.iter().enumerate() {
        let local = support.local_pick(chart, [u, v], world_picks.get(i).copied())?;
        if local.x == 0. && local.y == 0. {
            return Err(invalid("circular pick has no unique direction"));
        }
        let Some(phase) = span.phase(local) else {
            return Err(if span.endpoint(local).is_some() {
                invalid("ambiguous pick at split node")
            } else {
                invalid("pick outside the trimmed source")
            });
        };
        let j = pieces.partition_point(|part| bounds(part)[1] < phase);
        let part = CircularSupport { bounds: bounds(&pieces[j]), ..span };
        if part.endpoint(local).is_some() {
            return Err(invalid("ambiguous pick at split node"));
        }
        discarded.insert(j);
    }
    Ok(pieces.into_iter().enumerate()
        .filter_map(|(i, part)| (!discarded.contains(&i)).then_some(part)).collect())
}

#[derive(Clone, Copy)]
struct CircularSupport {
    placement: RigidPlacement,
    radius: f64,
    bounds: [f64; 2],
    closed: bool,
}

impl CircularSupport {
    fn new(curve: &Curve3D) -> Result<Self> {
        let (frame, radius, bounds, closed) = match *curve {
            Curve3D::Arc { frame, radius, angles } => (frame, radius, [angles.min, angles.max], false),
            Curve3D::Circle { frame, radius } => (frame, radius, [0., TAU], true),
            _ => return Err(unsupported("expected a line, arc or circle cutter")),
        };
        Ok(Self { placement: RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?, radius, bounds, closed })
    }

    fn local(self, point: Vec3) -> Result<Vec3> {
        Ok(self.placement.local_point(point).map_err(BrepV2Error::from)?)
    }

    fn local_pick(self, chart: Plane, [u, v]: [f64; 2], world: Option<Vec3>) -> Result<Vec3> {
        if let Some(world) = world {
            return self.local(world);
        }
        let frame = self.placement.frame();
        // A legacy UV hit can only determine a curved source hit when
        // projection onto the cursor chart has a unique inverse.
        let direction = frame.normal.dot(chart.normal);
        if direction == 0. {
            return Err(invalid("edge-on circular edit needs a world-space pick"));
        }
        let point = chart.point_at(u, v);
        let height = frame.normal.dot(frame.origin - point) / direction;
        self.local(point + chart.normal * height)
    }

    fn at(self, phase: f64) -> Vec3 {
        let (s, c) = angles::sin_cos(phase);
        self.placement.frame().point_at(self.radius * c, self.radius * s)
    }

    fn contains(self, p: Vec3) -> bool {
        p.z.abs() <= GEOMETRY_TOLERANCE
            && (angles::radial_distance(p.x, p.y) - self.radius).abs() <= GEOMETRY_TOLERANCE
    }

    fn phase(self, p: Vec3) -> Option<f64> {
        let bearing = angles::bearing(p.x, p.y);
        if self.closed {
            let phase = if bearing < 0. { angles::add_turns(bearing, 1.) } else { bearing };
            Some(if phase == TAU { 0. } else { phase })
        } else {
            angles::interior_phase(bearing, self.bounds[0], self.bounds[1])
        }
    }

    fn endpoint(self, p: Vec3) -> Option<f64> {
        if self.closed {
            return None;
        }
        let phase = angles::bearing(p.x, p.y);
        self.bounds.into_iter().find(|&a| {
            let (s, c) = angles::sin_cos(a);
            let gap = (phase - angles::bearing(c, s)).abs();
            gap.min(TAU - gap) <= 8. * f64::EPSILON * TAU
        })
    }

    fn check_point(self, phase: f64, world: Vec3) -> Result<()> {
        if self.at(phase).distance(world) <= GEOMETRY_TOLERANCE {
            Ok(())
        } else {
            Err(unsupported("split point cannot be represented at model precision"))
        }
    }

    fn knife_cuts(self, cutter: &Curve3D, cuts: &mut Vec<f64>) -> Result<()> {
        if let Curve3D::NurbsCurve { curve } = cutter {
            return self.linear_spline_cuts(curve, cuts);
        }
        let disc = |center, radius| Curve2D::Circle { center, radius, sense: CurveSense2D::Forward };
        let frame = self.placement.frame();
        let mut circular = None;
        let knife = match *cutter {
            Curve3D::Line { start, end } => {
                let (a, b) = (self.local(start)?, self.local(end)?);
                if a.z.abs().max(b.z.abs()) > GEOMETRY_TOLERANCE {
                    // A transverse finite line only meets the source plane once.
                    if a.z != b.z {
                        let t = a.z / (a.z - b.z);
                        if (0. ..=1.).contains(&t) {
                            let world = line_at(start, end, t);
                            let local = self.local(world)?;
                            if self.contains(local) {
                                self.push_knife_point(local, world, cuts)?;
                            }
                        }
                    }
                    return Ok(());
                }
                Curve2D::Line { start: [a.x, a.y], end: [b.x, b.y] }
            }
            _ => {
                let support = Self::new(cutter)?;
                let knife_frame = support.placement.frame();
                match plane_section(frame, knife_frame) {
                    PlaneSection::Separate => return Ok(()),
                    PlaneSection::Crossing { x, y, distance } => {
                        return self.circular_section_cuts(support, x, y, distance, cuts);
                    }
                    PlaneSection::Coincident => {}
                }
                let center = self.local(knife_frame.origin)?;
                circular = Some(support);
                disc([center.x, center.y], support.radius)
            }
        };
        let PairEvents::Points(events) = intersect_curves(disc([0., 0.], self.radius), knife)? else {
            return Err(unsupported("cutter shares the circular support; no isolated intersection"));
        };
        for event in events {
            let [x, y] = event.point;
            let local = Vec3::new(x, y, 0.);
            let world = frame.point_at(x, y);
            if self.phase(local).is_none() {
                continue;
            }
            if !(self.local(world)?.distance(local) <= GEOMETRY_TOLERANCE) {
                return Err(unsupported("intersection loses precision in world coordinates"));
            }
            if let Some(support) = circular {
                // Apply the finite cutter's own phase even when its basis is
                // rotated, reversed, or unwrapped across the chart seam.
                let p = support.local(world)?;
                let Some(phase) = support.phase(p).or_else(|| support.endpoint(p)) else { continue };
                support.check_point(phase, world)?;
            } else if let Curve3D::Line { start, end } = *cutter {
                let t = event.parameters[1];
                if !(world.distance(line_at(start, end, t)) <= GEOMETRY_TOLERANCE) {
                    return Err(unsupported("intersection is outside finite line at model precision"));
                }
            }
            self.push_knife_point(local, world, cuts)?;
        }
        Ok(())
    }

    fn circular_section_cuts(self, cutter: Self, x: f64, y: f64, distance: f64, cuts: &mut Vec<f64>) -> Result<()> {
        let frame = self.placement.frame();
        for [u, v] in circle_section(self.radius, x, y, distance).into_iter().flatten() {
            let local = Vec3::new(u, v, 0.);
            let Some(phase) = self.phase(local) else { continue };
            let world = frame.point_at(u, v);
            let hit = cutter.local(world)?;
            if !cutter.contains(hit) {
                continue;
            }
            let Some(knife_phase) = cutter.phase(hit).or_else(|| cutter.endpoint(hit)) else { continue };
            let knife_point = cutter.at(knife_phase);
            if !(knife_point.distance(world) <= GEOMETRY_TOLERANCE) {
                continue;
            }
            let authored = self.at(phase);
            if !(self.local(world)?.distance(local) <= GEOMETRY_TOLERANCE
                && authored.distance(knife_point) <= GEOMETRY_TOLERANCE)
            {
                return Err(unsupported("intersection loses precision in world coordinates"));
            }
            self.push_knife_point(local, world, cuts)?;
        }
        Ok(())
    }

    fn linear_spline_cuts(self, curve: &NurbsCurve, cuts: &mut Vec<f64>) -> Result<()> {
        if curve.degree != 1 {
            return Err(unsupported("higher-degree spline cutter needs isolated curve intersections"));
        }
        let mut span_cuts = Vec::with_capacity(2);
        for (i, span) in curve.control_points.windows(2).enumerate() {
            if curve.knots[i + 1] == curve.knots[i + 2] {
                continue;
            }
            // A nonzero degree-one knot span uses these two poles only.
            // Positive weights change its parameterization, not its locus.
            let (start, end) = (span[0].pos, span[1].pos);
            let mut vertices = [None; 2];
            for (slot, p) in vertices.iter_mut().zip([start, end]) {
                let local = self.local(p)?;
                if self.contains(local) {
                    let before = cuts.len();
                    self.push_knife_point(local, p, cuts)?;
                    if cuts.len() != before {
                        *slot = Some(p);
                    }
                }
            }
            if start != end {
                self.knife_cuts(&Curve3D::Line { start, end }, &mut span_cuts)?;
                // The same authored vertex can be hit from either side of a
                // knot (including the closed seam). Use its certified world
                // point rather than creating a tiny arc from solver roundoff.
                cuts.extend(span_cuts.drain(..).filter(|&phase| {
                    !vertices.into_iter().flatten().any(|p| self.at(phase).distance(p) <= GEOMETRY_TOLERANCE)
                }));
            }
        }
        Ok(())
    }

    fn push_knife_point(self, local: Vec3, world: Vec3, cuts: &mut Vec<f64>) -> Result<()> {
        if let Some(phase) = self.phase(local) {
            if !self.endpoint(local).is_some_and(|a| self.at(a).distance(world) <= GEOMETRY_TOLERANCE) {
                self.check_point(phase, world)?;
                cuts.push(phase);
            }
        }
        Ok(())
    }
}

enum PlaneSection {
    Coincident,
    Separate,
    Crossing { x: f64, y: f64, distance: f64 },
}

fn plane_section(source: Plane, cutter: Plane) -> PlaneSection {
    let a = source.normal;
    let b = cutter.normal;
    // Keep the low part of the subtracted product; for nearly parallel
    // normals the meaningful direction can be entirely in those low bits.
    let det = |a: f64, b: f64, c: f64, d: f64| {
        let p = c * d;
        a.mul_add(b, -p) + (-c).mul_add(d, p)
    };
    let t = Vec3::new(det(a.y, b.z, a.z, b.y), det(a.z, b.x, a.x, b.z), det(a.x, b.y, a.y, b.x));
    let scale = t.x.abs().max(t.y.abs()).max(t.z.abs());
    let offset = cutter.origin - source.origin;
    let p = [offset.x * b.x, offset.y * b.y, offset.z * b.z];
    let (sum, carry1) = two_sum(p[0], p[1]);
    let (sum, carry2) = two_sum(sum, p[2]);
    let signed = sum + (carry1 + carry2 + offset.x.mul_add(b.x, -p[0])
        + offset.y.mul_add(b.y, -p[1]) + offset.z.mul_add(b.z, -p[2]));
    if scale == 0. {
        // Recreating the exact rounded center also admits ordinary authored
        // in-plane translations whose origin addition rounded one component.
        // A genuinely separated plane must not be projected onto the source.
        let roundoff = 4. * f64::EPSILON * (p[0].abs() + p[1].abs() + p[2].abs());
        return if signed.abs() <= GEOMETRY_TOLERANCE
            && (signed.abs() <= roundoff
                || source.point_at(offset.dot(source.x_axis), offset.dot(source.y_axis)) == cutter.origin)
        {
            PlaneSection::Coincident
        } else {
            PlaneSection::Separate
        };
    }
    let n = Vec3::new(t.x / scale, t.y / scale, t.z / scale).cross(a);
    let (x, y) = (n.dot(source.x_axis), n.dot(source.y_axis));
    let length = angles::radial_distance(x, y);
    PlaneSection::Crossing { x: x / length, y: y / length, distance: (signed / length) / scale }
}

fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let part_b = sum - a;
    (sum, (a - (sum - part_b)) + (b - part_b))
}

fn circle_section(radius: f64, x: f64, y: f64, distance: f64) -> [Option<[f64; 2]>; 2] {
    let d = distance.abs();
    if !(d <= radius) {
        return [None, None];
    }
    // Separate the square roots so neither a shallow secant nor a small
    // radius is lost by forming r² − d² or by rounding d/r to one.
    let half = (radius - d).sqrt() * radius.sqrt() * (1. + d / radius).sqrt();
    let at = |t| [(-y).mul_add(t, x * distance), x.mul_add(t, y * distance)];
    [Some(at(half)), (half != 0.).then(|| at(-half))]
}

/// Cut a finite line and finite circular arc by native length from the
/// same certified contact. Picks choose contact and retained side only.
pub(in crate::brep::v2::session) fn chamfer_line_arc(
    start: Vec3, end: Vec3, arc: &Curve3D, [line_pick, arc_pick]: [Vec3; 2],
    [line_setback, arc_setback]: [f64; 2],
) -> Result<(Curve3D, Curve3D, Vec3, Vec3)> {
    let support = CircularSupport::new(arc)?;
    let [lo, hi] = support.bounds;
    let radius = support.radius;
    let frame = support.placement.frame();
    let (a, b) = (support.local(start)?, support.local(end)?);
    if a.z.abs().max(b.z.abs()) > GEOMETRY_TOLERANCE {
        return Err(invalid("the line must lie in the authored arc plane"));
    }
    let span = distance(start, end)?;
    let hit = support.local(arc_pick)?;
    let picked_phase = support.endpoint(hit).or_else(|| support.phase(hit))
        .filter(|_| hit.x != 0. || hit.y != 0.)
        .ok_or_else(|| invalid("pick a retained side on the finite arc"))?;
    let line_station = (line_pick - start).dot((end - start) * (1. / span));
    let disc = Curve2D::Circle { center: [0., 0.], radius, sense: CurveSense2D::Forward };
    let rail = Curve2D::Line { start: [a.x, a.y], end: [b.x, b.y] };
    let PairEvents::Points(events) = intersect_curves(disc, rail)? else {
        return Err(invalid("the two curves do not have an isolated chamfer contact"));
    };
    let mut best: Option<(f64, f64, f64)> = None;
    let mut tied = false;
    for event in events {
        let [x, y] = event.point;
        let local = Vec3::new(x, y, 0.);
        let Some(phase) = support.endpoint(local).or_else(|| support.phase(local)) else { continue };
        let t = event.parameters[1];
        let world = line_at(start, end, t);
        if support.at(phase).distance(world) > GEOMETRY_TOLERANCE {
            return Err(invalid("line and arc contact is not representable in world coordinates"));
        }
        let score = (t * span - line_station).abs() + radius * (phase - picked_phase).abs();
        match best {
            None => best = Some((score, t, phase)),
            Some((current, _, _)) if score + GEOMETRY_TOLERANCE < current => {
                best = Some((score, t, phase)); tied = false;
            }
            Some((current, _, _)) if (score - current).abs() <= GEOMETRY_TOLERANCE => tied = true,
            _ => {}
        }
    }
    let (_, t, contact_phase) = best.ok_or_else(|| invalid("no contact on both finite curves"))?;
    if tied {
        return Err(invalid("choose the chamfer end closer to one intersection"));
    }
    let line_side = line_station - t * span;
    let arc_side = picked_phase - contact_phase;
    if line_side.abs() <= GEOMETRY_TOLERANCE || (arc_side * radius).abs() <= GEOMETRY_TOLERANCE {
        return Err(invalid("pick a retained side away from the intersection"));
    }
    let line_cut = t + (line_setback / span).copysign(line_side);
    let arc_cut = contact_phase + (arc_setback / radius).copysign(arc_side);
    if !(0. < line_cut && line_cut < 1. && lo < arc_cut && arc_cut < hi) {
        return Err(invalid("chamfer distance consumes the retained curve"));
    }
    let p = line_at(start, end, line_cut);
    let q = support.at(arc_cut);
    if (distance(line_at(start, end, t), p)? - line_setback).abs() > GEOMETRY_TOLERANCE ||
        ((arc_cut - contact_phase).abs() * radius - arc_setback).abs() > GEOMETRY_TOLERANCE ||
        line_cut == t || arc_cut == contact_phase || distance(p, q)? <= GEOMETRY_TOLERANCE {
        return Err(invalid("chamfer setback or connector is not representable at model precision"));
    }
    let line = if line_side < 0. { Curve3D::Line { start, end:p } }
        else { Curve3D::Line { start:p, end } };
    let range = if arc_side < 0. { ParameterRange { min:lo, max:arc_cut } }
        else { ParameterRange { min:arc_cut, max:hi } };
    // Keep the exact stored frame, not the normalized calculation placement.
    let Curve3D::Arc { frame: authored_frame, .. } = arc else {
        return Err(invalid("expected a finite arc"));
    };
    let arc = Curve3D::Arc { frame: *authored_frame, radius, angles: range };
    let (sin, cos) = angles::sin_cos(arc_cut);
    let raw_endpoint = authored_frame.point_at(radius * cos, radius * sin);
    if raw_endpoint.distance(q) > GEOMETRY_TOLERANCE {
        return Err(invalid("chamfer endpoint is not representable in the authored arc frame"));
    }
    Ok((line, arc, p, raw_endpoint))
}

fn line_at(start: Vec3, end: Vec3, t: f64) -> Vec3 {
    if t <= 0.5 {
        start + (end - start) * t
    } else {
        end + (start - end) * (1. - t)
    }
}

// Reuse the same named chart and bounded member readers as CurveEditV2.
pub(in crate::brep::v2::session) fn chart_wire<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<KernelLocalPlaneV2, D::Error> {
    strict_chart(d)
}
pub(in crate::brep::v2::session) fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    let xs = read_bounded(d)?;
    if xs.len() > 64 {
        return Err(serde::de::Error::custom("at most 64 operands"));
    }
    Ok(xs)
}
pub(in crate::brep::v2::session) fn points_wire<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Vec3>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Point(
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")] Vec3,
    );
    Ok(bounded::<_, Point>(d)?.into_iter().map(|p| p.0).collect())
}
