//! Curve authoring with one journal entry. Poles and analytic supports come
//! exclusively from the immutable source entity, not a display cache.
use super::session_curve_edit::Chart;
use super::*;
use crate::brep::v2::{
    command::KernelLocalPlaneV2,
    curve_2d::{
        corner_join::{fillet_corners_2d, fillet_polyline, PolylineFillet},
        Curve2D,
    },
    session_curve_create::{create_nurbs, validate_analytic},
};
use crate::curve::NurbsCurve;
use serde::{Deserialize, Serialize};

#[path = "session_architect_divide.rs"]
mod divide;
#[cfg(test)]
#[path = "session_architect_curves_tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArchitectDivisionV2 {
    Count { segments: u32 },
    Length { spacing: f64 },
}

fn bad(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "architect curve command",
        reason: s.into(),
    }
    .into()
}
fn unsupported(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "architect curve editing",
        reason: s.into(),
    }
    .into()
}
fn source<'a>(s: &'a KernelSessionV2, id: &EntityIdV2) -> Result<&'a Curve3D> {
    match s.entity(id) {
        Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve),
        Some(_) => Err(bad("expected a standalone curve")),
        None => Err(KernelSessionErrorV2::MissingEntity(id.clone())),
    }
}
fn input(s: &KernelSessionV2, ids: &[EntityIdV2], prefix: &str) -> Result<()> {
    if !(1..=64).contains(&ids.len()) || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(bad("expected one to 64 distinct source curves"));
    }
    // This prefix is replicated into as many as 256 model and history IDs.
    if prefix.len() > 192 {
        return Err(bad("output prefix exceeds 192 UTF-8 bytes"));
    }
    valid_id(prefix, "output prefix")?;
    s.check_exact_edit_access(ids)
}
fn named(prefix: &str, i: usize) -> EntityIdV2 {
    EntityIdV2(format!("{prefix}:{i}"))
}
fn check_poly(c: &NurbsCurve) -> bool {
    let n = c.control_points.len();
    c.degree == 1
        && (2..=4096).contains(&n)
        && c.knots.len() == n + 2
        && c.knots[0] == c.knots[1]
        && c.knots[n] == c.knots[n + 1]
        && c.knots[1..=n].windows(2).all(|w| w[0] < w[1])
        && c.control_points.iter().all(|p| p.weight == 1.)
        && (c.control_points[0].pos == c.control_points[n - 1].pos) == c.closed
}
fn ctrl(p: Vec3, w: f64) -> [f64; 4] {
    [p.x, p.y, p.z, w]
}

/// A chain of quadratic rational Bézier cells. In a quarter turn the ratio
/// w1²/(w0*w2)=1/2 is exact with (1,1,2) or (2,1,1), unlike sqrt(1/2)
/// rounded to binary64. Alternating the weights prevents exponential growth.
struct Quad {
    p: Vec<[f64; 4]>,
    end: Vec3,
    w: f64,
}
impl Quad {
    fn new(p: Vec3) -> Self {
        Self {
            p: vec![ctrl(p, 1.)],
            end: p,
            w: 1.,
        }
    }
    fn line(&mut self, end: Vec3) -> Result<()> {
        if self.end == end {
            return Err(bad("zero-length line in composite curve"));
        }
        // Repeated start is an exact (nonconstant) straight Bézier span.
        // Select a representable true midpoint when available for regular
        // endpoint derivatives, falling back only if it rounds off the line.
        let mid = Vec3::new(
            self.end.x * 0.5 + end.x * 0.5,
            self.end.y * 0.5 + end.y * 0.5,
            self.end.z * 0.5 + end.z * 0.5,
        );
        let mids = [
            (self.end.x, end.x, mid.x),
            (self.end.y, end.y, mid.y),
            (self.end.z, end.z, mid.z),
        ];
        let regular = mids.iter().all(|&(a, b, m)| {
            let x = a * 0.5;
            let y = b * 0.5;
            let z = m - x;
            x * 2. == a && y * 2. == b && (x - (m - z)) + (y - z) == 0.
        });
        self.p
            .push(ctrl(if regular { mid } else { self.end }, self.w));
        self.p.push(ctrl(end, self.w));
        self.end = end;
        Ok(())
    }
    fn quarter(&mut self, tangent: Vec3, end: Vec3) {
        self.w = if self.w == 1. { 2. } else { 1. };
        self.p.push(ctrl(tangent, 1.));
        self.p.push(ctrl(end, self.w));
        self.end = end;
    }
    fn fillet(&mut self, corner: PolylineFillet, end: Vec3, radius: f64) -> Result<()> {
        // The original vertex is the tangent intersection for a single span.
        // Use it directly at small turns, avoiding subtraction of huge radial
        // coordinates for a shallow turn with a large radius.
        if corner.turn <= std::f64::consts::FRAC_PI_2 {
            self.p.push(ctrl(corner.vertex, (corner.turn * 0.5).cos()));
            self.p.push(ctrl(end, 1.));
        } else {
            let x = corner.incoming.cross(corner.normal).normalize();
            let frame = tomo_geom::Plane {
                origin: x * -radius,
                x_axis: x,
                y_axis: corner.incoming,
                normal: corner.normal,
            };
            let basis = NurbsCurve::arc_on_plane(frame, radius, 0., corner.turn.to_degrees())
                .map_err(BrepV2Error::from)?;
            let last = basis.control_points.len() - 1;
            for (i, q) in basis.control_points.into_iter().enumerate() {
                let p = match i {
                    0 => self.end,
                    i if i == last => end,
                    _ => self.end + q.pos,
                };
                if !((p - self.end).distance(q.pos) <= GEOMETRY_TOLERANCE) {
                    return Err(bad("fillet arc cannot be represented at model precision"));
                }
                if i != 0 {
                    self.p.push(ctrl(p, q.weight));
                }
            }
        }
        self.end = end;
        Ok(())
    }
    fn finish(self, closed: bool) -> Result<Curve3D> {
        let n = (self.p.len() - 1) / 2;
        let mut knots = vec![0.; 3];
        for i in 1..n {
            knots.extend([i as f64; 2]);
        }
        knots.extend([n as f64; 3]);
        Ok(create_nurbs(2, knots, self.p, closed)?)
    }
}
fn round_quarters(c: &NurbsCurve, chart: &Chart, radius: f64) -> Result<Curve3D> {
    let uv = c
        .control_points
        .iter()
        .map(|p| chart.project(p.pos))
        .collect::<Result<Vec<_>>>()?;
    let segments = uv
        .windows(2)
        .map(|p| Curve2D::Line {
            start: p[0],
            end: p[1],
        })
        .collect::<Vec<_>>();
    let rounded = fillet_corners_2d(&segments, radius, c.closed)?;
    let Some(Curve2D::Line { start, .. }) = rounded.first() else {
        return Err(bad("missing first trimmed line"));
    };
    let mut path = Quad::new(chart.lift(*start)?);
    let mut turns = 0;
    for (i, &part) in rounded.iter().enumerate() {
        match part {
            Curve2D::Line { start, end } => {
                if chart.lift(start)? != path.end {
                    return Err(bad("fillet chain disconnected"));
                }
                path.line(chart.lift(end)?)?;
            }
            Curve2D::Arc { center, .. } => {
                let (Some(Curve2D::Line { end: a, .. }), Some(Curve2D::Line { start: b, .. })) = (
                    i.checked_sub(1).and_then(|j| rounded.get(j)),
                    rounded.get((i + 1) % rounded.len()),
                ) else {
                    return Err(bad("missing incident tangent lines"));
                };
                let mut t = [0.; 2];
                for k in 0..2 {
                    t[k] = if a[k] == center[k] {
                        b[k]
                    } else if b[k] == center[k] {
                        a[k]
                    } else {
                        return Err(bad("uncertified quarter tangency"));
                    };
                }
                path.quarter(chart.lift(t)?, chart.lift(*b)?);
                turns += 1;
            }
            _ => return Err(bad("unexpected rounded support")),
        }
    }
    if turns == 0 {
        return Err(bad("polyline has no corners to fillet"));
    }
    path.finish(c.closed)
}
fn round(curve: &Curve3D, chart: KernelLocalPlaneV2, radius: f64) -> Result<Curve3D> {
    let Curve3D::NurbsCurve { curve: c } = curve else {
        return Err(unsupported("FilletCorners requires an authored polyline"));
    };
    if !check_poly(c) {
        return Err(unsupported("expected a clamped unit-weight linear polyline"));
    }
    // Journals replay the command: retain the original exact controls, knots
    // and weights whenever the previous implementation succeeded.
    if let Ok(result) = Chart::new(chart).and_then(|chart| round_quarters(c, &chart, radius)) {
        return Ok(result);
    }
    let vertices = c.control_points.iter().map(|c| c.pos).collect::<Vec<_>>();
    let rounded = fillet_polyline(&vertices, radius, c.closed, GEOMETRY_TOLERANCE)?;
    let mut path = Quad::new(rounded.lines[0][0]);
    for (i, &[start, end]) in rounded.lines.iter().enumerate() {
        if start != end {
            path.line(end)?;
        }
        if let Some(corner) = rounded.after[i] {
            let next = rounded.lines[(i + 1) % rounded.lines.len()][0];
            path.fillet(corner, next, radius)?;
        }
    }
    path.finish(c.closed)
}
fn transverse(c: &NurbsCurve) -> Result<bool> {
    let o = c.control_points[0].pos;
    let axis = c
        .control_points
        .iter()
        .map(|p| p.pos - o)
        .find(|v| v.length() > GEOMETRY_TOLERANCE);
    let Some(v) = axis else {
        return Ok(false);
    };
    let l = v.length();
    if !l.is_finite() {
        return Err(bad("unrepresentable closure span"));
    }
    let axis = v * (1. / l);
    Ok(c.control_points
        .iter()
        .map(|p| (p.pos - o).cross(axis).length())
        .any(|n| n.is_finite() && n > GEOMETRY_TOLERANCE))
}
fn close_quarter_arc(
    frame: tomo_geom::Plane,
    radius: f64,
    angles: crate::brep::v2::ParameterRange,
) -> Result<Curve3D> {
    // Preserve the original exact quarter-arc basis on historical inputs.
    let q = std::f64::consts::FRAC_PI_2;
    let k = |a: f64| {
        (-8i32..=8)
            .find(|&i| i as f64 * q == a)
            .ok_or_else(|| unsupported("CloseCrv arc requires quarter-turn endpoints"))
    };
    let a = k(angles.min)?;
    let b = k(angles.max)?;
    if !(1..=3).contains(&(b - a)) {
        return Err(bad("expected an open arc, not a full turn"));
    }
    let ch = Chart::new(KernelLocalPlaneV2 {
        origin: frame.origin,
        x_axis: frame.x_axis,
        y_axis: frame.y_axis,
        normal: frame.normal,
    })?;
    let radial = |i: i32| {
        [[radius, 0.], [0., radius], [-radius, 0.], [0., -radius]][i.rem_euclid(4) as usize]
    };
    let start = ch.lift(radial(a))?;
    let mut out = Quad::new(start);
    for i in a..b {
        let u = radial(i);
        let v = radial(i + 1);
        out.quarter(ch.lift([u[0] + v[0], u[1] + v[1]])?, ch.lift(v)?);
    }
    out.line(start)?;
    out.finish(true)
}

fn close(curve: &Curve3D) -> Result<Curve3D> {
    if let Curve3D::Arc { frame, radius, angles } = curve {
        validate_analytic(curve)?;
        // Old authored journals verify the original pole and knot bits.
        if let Ok(previous) = close_quarter_arc(*frame, *radius, *angles) {
            return Ok(previous);
        }
        // Start with the authored radial phase and pass only the sweep to
        // the existing analytic arc-to-rational-basis constructor.
        let (sin, cos) = angles.min.sin_cos();
        let basis = tomo_geom::Plane {
            x_axis: frame.x_axis * cos + frame.y_axis * sin,
            y_axis: frame.y_axis * cos - frame.x_axis * sin,
            ..*frame
        };
        let sweep = (angles.max - angles.min).to_degrees();
        let arc = NurbsCurve::arc_on_plane(basis, *radius, 0., sweep)
            .map_err(BrepV2Error::from)?;
        if arc.control_points[0].pos == arc.control_points[arc.control_points.len() - 1].pos {
            return Err(bad("sub-tolerance closing chord"));
        }
        return append_closing_chord(&arc);
    }
    let Curve3D::NurbsCurve { curve: c } = curve else {
        return Err(unsupported("CloseCrv requires an open noncollinear curve; lines and closed conics cannot be closed"));
    };
    if c.closed {
        return Err(bad("curve is already closed"));
    }
    let (a,b)=c.domain();
    let c=if c.knots[..=c.degree].iter().all(|&k|k==a)
        && c.knots[c.control_points.len()..].iter().all(|&k|k==b)
    {
        std::borrow::Cow::Borrowed(c)
    } else {
        std::borrow::Cow::Owned(super::session_exact_replace::clamp_spline_ends(c)?)
    };
    if !transverse(&c)? { return Err(bad("curve is collapsed or collinear")); }
    append_closing_chord(&c)
}

fn append_closing_chord(c: &NurbsCurve) -> Result<Curve3D> {
    let (p, n) = (c.degree, c.control_points.len());
    let (a, b) = c.domain();
    let first = c.control_points[0].pos;
    let last = c.control_points[n - 1].pos;
    let mut poles = c
        .control_points
        .iter()
        .map(|q| ctrl(q.pos, q.weight))
        .collect::<Vec<_>>();
    let mut knots = c.knots.clone();
    if first != last {
        let interval_end=|a:f64,b:f64| {
            let valid=|t:f64|t>b && (t-a).is_finite();
            let full=b+(b-a);
            if valid(full) { Some(full) } else { Some(b.next_up()).filter(|&t|valid(t)) }
        };
        if let Some(next)=interval_end(a,b) {
            // Keep historical knot and pole bits on already supported
            // inputs. Repeating the chord endpoints is exact for any degree.
            knots.pop();
            knots.extend(std::iter::repeat(next).take(p + 1));
            poles.extend(std::iter::repeat(ctrl(last,c.control_points[n-1].weight)).take(p-1));
            poles.push(ctrl(first,c.control_points[0].weight));
        } else if let Some(previous)=interval_end(-b,-a).map(|t|-t) {
            // At the representable right limit, put the same chord before
            // the source rather than renumbering the original parameters.
            knots.splice(..1,std::iter::repeat(previous).take(p+1));
            poles.splice(..0,std::iter::once(ctrl(last,c.control_points[n-1].weight))
                .chain(std::iter::repeat(ctrl(first,c.control_points[0].weight)).take(p-1)));
        } else {
            return Err(bad("cannot allocate a finite closing knot span"));
        }
    }
    Ok(create_nurbs(p, knots, poles, true)?)
}

impl KernelSessionV2 {
    pub(super) fn prepare_architect_curve_replacement(
        &self,
        sources: Vec<EntityIdV2>,
        prefix: String,
        fillet: Option<(KernelLocalPlaneV2, f64)>,
    ) -> Result<Option<EntityEdit>> {
        input(self, &sources, &prefix)?;
        if let Some((chart, _)) = fillet {
            // Keep the existing wire contract, but a spatial polyline's own
            // incident edges, not the UI work plane, determine each fillet.
            RigidPlacement::try_from(tomo_geom::Plane::from(chart)).map_err(BrepV2Error::from)?;
        }
        let mut parts = Vec::with_capacity(sources.len());
        for (i, id) in sources.into_iter().enumerate() {
            let curve = source(self, &id)?;
            let out = match fillet {
                Some((chart, radius)) => round(curve, chart, radius)?,
                // A closed source is already the requested result. Leave its
                // geometry and document row untouched; preserve input ordinals.
                None if matches!(curve, Curve3D::Circle { .. } | Curve3D::Ellipse { .. })
                    || matches!(curve, Curve3D::NurbsCurve { curve } if curve.closed) => continue,
                None => close(curve)?,
            };
            parts.push((
                vec![id],
                vec![KernelEntityV2::Curve {
                    id: named(&prefix, i + 1),
                    curve: out,
                }],
                vec![],
            ));
        }
        if parts.is_empty() {
            return Ok(None);
        }
        self.finish_replacement_parts(parts)
    }
    pub(super) fn prepare_architect_divide(
        &self,
        sources: Vec<EntityIdV2>,
        prefix: String,
        division: ArchitectDivisionV2,
        mark_ends: bool,
    ) -> Result<Option<EntityEdit>> {
        self.prepare(self.divide_point_command(&sources, &prefix, &division, mark_ends)?)
    }

    /// Compute the canonical Divide points from this revision without writing
    /// geometry, claiming IDs or advancing history. The caller can bind the
    /// points to an explicit destination layer, then preview/commit against
    /// the same revision using the existing native transaction.
    pub fn prepare_divide_stations_at(
        &self,
        expected_revision: u64,
        sources: &[EntityIdV2],
        prefix: &str,
        division: &ArchitectDivisionV2,
        mark_ends: bool,
    ) -> Result<KernelCommandV2> {
        self.check_revision(expected_revision)?;
        let command = self.divide_point_command(sources, prefix, division, mark_ends)?;
        // The same point-batch validation checks actual output count and IDs
        // in both paths. Preparing the edit here is read-only.
        self.prepare(command.clone())?;
        Ok(command)
    }

    fn divide_point_command(
        &self,
        sources: &[EntityIdV2],
        prefix: &str,
        division: &ArchitectDivisionV2,
        mark_ends: bool,
    ) -> Result<KernelCommandV2> {
        input(self, sources, prefix)?;
        let mut rows = Vec::new();
        for id in sources {
            for point in divide::nodes(source(self, id)?, division, mark_ends, 256 - rows.len())? {
                rows.push(super::session_batch_types::KernelPointV2 {
                    id: named(prefix, rows.len() + 1),
                    point,
                });
            }
        }
        Ok(KernelCommandV2::PointBatch { points: rows })
    }
}
