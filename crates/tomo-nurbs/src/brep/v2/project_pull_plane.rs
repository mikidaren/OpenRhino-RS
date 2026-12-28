//! Affine curve projection against the actual trimmed planar face.
use super::*;
use super::super::deterministic_curve_angles::{add_turns, sin_cos};
use super::super::{measure::Iv, projection::Dyadic};
use crate::{ControlPoint, NurbsCurve};
use std::collections::BTreeMap;
#[path = "project_pull_param_trim.rs"]
mod param_trim;
#[path = "project_cylinder_line.rs"]
mod cylinder_line;
#[path = "project_pull_circular_hole.rs"]
mod circular_hole;
pub use cylinder_line::{project_line_to_cylindrical_face, CylinderProjectionBranch, CylinderProjectionPiece};

fn unavailable(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "Project/Pull",
        reason: reason.into(),
    }
}

fn rings(body: &BrepBodyV2, face: &Face) -> R<Vec<Vec<ProfileSegment>>> {
    let outer = face.outer_loop.as_ref().ok_or_else(|| unavailable("face has no outer trim"))?;
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, &c.pcurve)).collect();
    std::iter::once(outer)
        .chain(&face.inner_loops)
        .map(|id| {
            let ring = body.loops.iter().find(|l| &l.id == id)
                .ok_or_else(|| unavailable("face trim is missing"))?;
            ring.coedges.iter().map(|id| match coedges.get(id) {
                Some(PCurve2D::Line { start, end, .. }) => Ok(ProfileSegment::Line {
                    start: *start, end: *end,
                }),
                Some(PCurve2D::Arc { center, radius, angles, reversed }) => {
                    let (start, end) = if *reversed { (angles.max, angles.min) } else { (angles.min, angles.max) };
                    Ok(ProfileSegment::Arc {
                        center: *center, radius: *radius, start_angle: start, sweep_angle: end - start,
                    })
                }
                _ => Err(unavailable("the face needs analytic line or arc trims")),
            }).collect()
        })
        .collect()
}

fn covers(rings: &[Vec<ProfileSegment>], q: Uv, t: f64) -> R<bool> {
    if rings.iter().flatten().any(|s| s.contains(q, t)) {
        return Ok(true);
    }
    if !inside(&rings[0], q, t)? {
        return Ok(false);
    }
    for hole in &rings[1..] {
        if inside(hole, q, t)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn components(v: Vec3, f: Plane) -> Vec3 {
    Vec3::new(v.dot(f.x_axis), v.dot(f.y_axis), v.dot(f.normal))
}

struct Projection {
    placement: RigidPlacement,
    chart: RigidPlacement,
    axis: Vec3,
    tolerance: f64,
}

impl Projection {
    fn new(placement: RigidPlacement, frame: Plane, direction: Option<Vec3>, tolerance: f64) -> R<Self> {
        let chart = RigidPlacement::try_from(frame).map_err(|_| unavailable("invalid face frame"))?;
        let axis = if let Some(d) = direction {
            let scale = d.x.abs().max(d.y.abs()).max(d.z.abs());
            if ![d.x, d.y, d.z].into_iter().all(f64::is_finite) || scale == 0. {
                return Err(unavailable("Project direction must be finite and nonzero"));
            }
            let d = Vec3::new(d.x / scale, d.y / scale, d.z / scale);
            let body_frame = placement.frame();
            let mut local = components(components(d, body_frame), frame);
            // Bound cancellation in the two composed dot products by the sum
            // of their absolute terms. A small but resolved normal component
            // (e.g. in XY) keeps its full value; there is no angular cutoff.
            let abs = |v: Vec3| Vec3::new(v.x.abs(), v.y.abs(), v.z.abs());
            let sum = |axis| abs(d).dot(abs(axis));
            let normal_terms = Vec3::new(sum(body_frame.x_axis), sum(body_frame.y_axis),
                sum(body_frame.normal)).dot(abs(frame.normal));
            if local.z.abs() <= 8. * f64::EPSILON * normal_terms {
                local.z = 0.;
            }
            local.normalize()
        } else {
            Vec3::unit_z()
        };
        Ok(Self { placement, chart, axis, tolerance })
    }

    fn local(&self, p: Vec3) -> R<Vec3> {
        self.placement.local_point(p).and_then(|p| self.chart.local_point(p))
            .map_err(|_| unavailable("the face chart cannot represent this location"))
    }

    fn vector(&self, v: Vec3) -> Vec3 {
        components(components(v, self.placement.frame()), self.chart.frame())
    }

    fn hit(&self, p: Vec3) -> R<Uv> {
        let axis = self.axis;
        if axis.z == 0. {
            return if p.z.abs() <= self.tolerance {
                Ok([p.x, p.y])
            } else {
                Err(unavailable("Project direction is parallel to the picked face"))
            };
        }
        Ok([p.x - p.z * axis.x / axis.z, p.y - p.z * axis.y / axis.z])
    }

    fn lift(&self, [u, v]: Uv, origin: Vec3) -> R<Vec3> {
        let world = self.placement.world_point(self.chart.frame().point_at(u, v))
            .map_err(|_| unavailable("the projected curve exceeds coordinate precision"))?;
        let chart_point = self.local(world)?;
        if !(chart_point.distance(Vec3::new(u, v, 0.)) <= self.tolerance
            && (chart_point - origin).cross(self.axis).length() <= self.tolerance)
        {
            return Err(unavailable("the projected curve cannot be represented at model tolerance"));
        }
        Ok(world)
    }
}

fn planar_face<'a>(body: &'a BrepBodyV2, id: &FaceId) -> R<(&'a Face, Plane)> {
    let face = body.faces.iter().find(|f| &f.id == id)
        .ok_or_else(|| unavailable("the picked face is not on this body"))?;
    let Surface3D::Plane { frame } = face.surface else {
        return Err(unavailable("the picked face has a nonplanar support"));
    };
    Ok((face, frame))
}

/// Prove that the owned coedges trace one full circle, including their
/// finite phase intervals, not just that they share a carrier. Only the
/// rounding of stored angles may account for a join's angular residual.
fn circular_hole_trim(
    ring: &Loop, coedges: &BTreeMap<&CoedgeId, &PCurve2D>, tolerance: f64,
) -> Option<(Uv, f64, f64)> {
    let PCurve2D::Arc { center, radius, reversed, .. } = **coedges.get(ring.coedges.first()?)?
        else { return None; };
    let directed = |id| {
        let PCurve2D::Arc { center:c, radius:r, angles, reversed:rev } = **coedges.get(id)?
            else { return None; };
        if c != center || r != radius || rev != reversed || !(angles.min < angles.max) { return None; }
        Some(if rev { (angles.max,angles.min) } else { (angles.min,angles.max) })
    };
    let ulp = |x:f64| x.abs().next_up() - x.abs();
    let mut winding = 0_i128;
    let mut gap: f64 = 0.;
    for i in 0..ring.coedges.len() {
        let (_,end) = directed(&ring.coedges[i])?;
        let (start,_) = directed(&ring.coedges[(i+1)%ring.coedges.len()])?;
        if start == end { continue; }
        let turns = ((end-start)/TAU).round();
        let lifted = if turns == 0. { start } else { add_turns(start,turns) };
        let difference = (end-lifted).abs();
        let roundoff = ((ulp(end)+ulp(start)).next_up()+ulp(lifted)).next_up();
        if !(difference <= roundoff) { return None; }
        let distance = (((difference+roundoff).next_up())*radius).next_up();
        if !(distance <= tolerance) { return None; }
        gap = gap.max(distance);
        winding = winding.checked_add(turns as i128)?;
    }
    (winding == if reversed { -1 } else { 1 }).then_some((center,radius,gap))
}

fn local_bounds(frame: Plane, point: [Iv; 3]) -> [Iv; 3] {
    let origin = [frame.origin.x,frame.origin.y,frame.origin.z];
    let offset = std::array::from_fn::<_, 3, _>(|i| point[i].plus(Iv::exact(-origin[i])));
    [frame.x_axis,frame.y_axis,frame.normal].map(|d|
        offset[0].scale(d.x).plus(offset[1].scale(d.y)).plus(offset[2].scale(d.z)))
}

impl BrepBodyV2 {
    /// A line with normal feet in an owned circular inner loop has a unique
    /// nearest arc unless it reaches the hole center. Other trims keep the
    /// existing line Pull path.
    pub fn pull_line_on_planar_circular_hole(
        &self, id: &FaceId, ends: [Vec3; 2], tolerance: f64,
    ) -> R<Option<NurbsCurve>> {
        let (face,frame) = planar_face(self,id)?;
        if face.inner_loops.is_empty() { return Ok(None); }
        let projection = Projection::new(self.placement,frame,None,tolerance)?;
        let feet = [projection.hit(projection.local(ends[0])?)?,projection.hit(projection.local(ends[1])?)?];
        let bounds = ends.map(|p| {
            let [x,y,_] = local_bounds(frame,local_bounds(self.placement.frame(),[p.x,p.y,p.z].map(Iv::exact)));
            [x,y]
        });
        let coedges = self.coedges.iter().map(|c| (&c.id,&c.pcurve)).collect();
        for inner in &face.inner_loops {
            let Some(ring) = self.loops.iter().find(|l| l.id == *inner) else { continue; };
            let Some((center,radius,trim_error)) = circular_hole_trim(ring,&coedges,tolerance) else { continue; };
            let Some((mut arc,authored_error)) = circular_hole::pull_line_in_circular_hole(
                center,radius,feet,Some(bounds),tolerance-trim_error,
            )? else { continue; };
            let mut lift_error: f64 = 0.;
            for pole in &mut arc.control_points {
                let uv = pole.pos;
                pole.pos = projection.lift([uv.x,uv.y],uv)?;
                lift_error = lift_error.max(projection.local(pole.pos)?.distance(uv));
            }
            // The positive rational basis bounds any world-write deformation
            // by the largest pole error, not by the (outside-circle) hull.
            if !(((trim_error+authored_error).next_up()+lift_error).next_up() <= tolerance) {
                return Err(unavailable("the closest circular arc exceeds world-coordinate precision"));
            }
            return Ok(Some(arc));
        }
        Ok(None)
    }
}

/// Direction is a bidirectional world-space projection axis. With no
/// direction, Pull uses normal feet inside the trim and true closest edges
/// on convex line-bounded faces. Multiple spans require a batch.
pub fn project_line_to_planar_face(
    body: &BrepBodyV2,
    id: &FaceId,
    ends: [Vec3; 2],
    direction: Option<Vec3>,
    tolerance: f64,
) -> R<[Vec3; 2]> {
    let (spans, full) = line_spans(body, id, ends, direction, tolerance)?;
    let [span] = spans.as_slice() else {
        if direction.is_none() {
            return Err(unavailable("the picked face gives multiple Pull spans; use a batch"));
        }
        return Err(unavailable("the picked face gives multiple disconnected projected spans"));
    };
    if direction.is_none() && !full {
        return Err(unavailable("the normal projection does not stay inside the picked face trim"));
    }
    Ok(*span)
}

/// Ordered, independently authored pieces of a projected line on the
/// selected face. Convex line-bounded Pull also returns its closest edge
/// spans, in source order. Other trims retain their normal-foot behavior.
pub fn project_line_spans_to_planar_face(
    body: &BrepBodyV2,
    id: &FaceId,
    ends: [Vec3; 2],
    direction: Option<Vec3>,
    tolerance: f64,
) -> R<Vec<[Vec3; 2]>> {
    line_spans(body, id, ends, direction, tolerance).map(|(spans, _)| spans)
}

fn line_spans(
    body: &BrepBodyV2,
    id: &FaceId,
    ends: [Vec3; 2],
    direction: Option<Vec3>,
    tolerance: f64,
) -> R<(Vec<[Vec3; 2]>, bool)> {
    let (face, frame) = planar_face(body, id)?;
    let projection = Projection::new(body.placement, frame, direction, tolerance)?;
    let [p, q] = [projection.local(ends[0])?, projection.local(ends[1])?];
    let [a, b] = [projection.hit(p)?, projection.hit(q)?];
    let length = dist(a, b);
    if !length.is_finite() || length <= tolerance {
        return Err(unavailable("the projected line collapses or exceeds coordinate precision"));
    }
    let rings = rings(body, face)?;
    let ranges = trim_intervals(&rings,a,b,length,tolerance)?;
    let unit = mul(sub(b,a),1./length);
    let at = |s| if s == length { b } else { add(a, mul(unit, s)) };
    let full = matches!(ranges.as_slice(), [[start, end]] if *start <= tolerance && length - end <= tolerance);
    if direction.is_none() && !full {
        if let Some(spans) = closest_convex_spans(&rings, [a,b], length, &projection)? {
            return Ok((spans, true));
        }
    }
    if ranges.is_empty() {
        return Err(unavailable("the line misses the picked face trim or lands only at a point"));
    }
    let output = |s| projection.lift(at(s), p.lerp(q, s / length));
    let spans = ranges.into_iter().map(|[start, end]| Ok([output(start)?, output(end)?]))
        .collect::<R<Vec<_>>>()?;
    Ok((spans, full))
}

#[derive(Clone, Copy)]
enum LinearForm { Across, Along }

// The interval bounds the actual stored chart coordinates. Resolve only
// ambiguous signs (including true collinearity) in exact dyadic arithmetic.
fn pull_form([a,b]: [Uv; 2], origin: Uv, q: Uv, form: LinearForm) -> R<Iv> {
    let iv = |x:f64,y:f64| if x == y { Iv::exact(0.) } else { Iv::exact(x).plus(Iv::exact(-y)) };
    let [x,y] = std::array::from_fn(|k| iv(b[k],a[k]));
    let [u,v] = std::array::from_fn(|k| iv(q[k],origin[k]));
    let mut value = match form {
        LinearForm::Across => x.times(v).plus(y.times(u).scale(-1.)),
        LinearForm::Along => x.times(u).plus(y.times(v)),
    };
    if value.lo <= 0. && value.hi >= 0. {
        let d = |x,y| Dyadic::from_f64(x)?.sub(Dyadic::from_f64(y)?);
        let (x,y,u,v) = (d(b[0],a[0])?,d(b[1],a[1])?,d(q[0],origin[0])?,d(q[1],origin[1])?);
        match match form {
            LinearForm::Across => x.mul(v)?.sub(y.mul(u)?)?,
            LinearForm::Along => x.mul(u)?.add(y.mul(v)?)?,
        }.significand.signum() {
            -1 => value.hi = 0.,
            1 => value.lo = 0.,
            _ => value = Iv::exact(0.),
        }
    }
    Ok(value)
}

fn negate(v: Iv) -> Iv { Iv { lo:-v.hi, hi:-v.lo } }

/// Intersect a source-parameter interval with one affine half-plane.
fn clip_pull_span(span: &mut [f64; 2], [a,b]: [Iv; 2], length: f64, tol: f64) -> R<()> {
    if span[0] >= span[1] || (a.lo >= 0. && b.lo >= 0.) { return Ok(()); }
    if a.hi <= 0. && b.hi <= 0. {
        *span = [0.,0.];
        return Ok(());
    }
    // At this point the endpoints have opposite signs. At an exact zero
    // the same rule yields the source endpoint without dividing by zero.
    let increasing = a.hi <= 0.;
    let (positive, negative) = if increasing { (b,negate(a)) } else { (a,negate(b)) };
    let numerator = if increasing { negative } else { positive };
    let crossing = numerator.deweight(positive.plus(negative))?;
    let lo = crossing.lo.clamp(0.,1.);
    let hi = crossing.hi.clamp(0.,1.);
    if ((hi-lo)*length).next_up() > tol {
        return Err(unavailable("the closest planar edge crossing exceeds model precision"));
    }
    let t = lo.midpoint(hi);
    if increasing { span[0] = span[0].max(t); } else { span[1] = span[1].min(t); }
    Ok(())
}

fn closest_convex_spans(
    rings: &[Vec<ProfileSegment>], source: [Uv; 2], length: f64, projection: &Projection,
) -> R<Option<Vec<[Vec3; 2]>>> {
    let [outer] = rings else { return Ok(None); };
    let Some(edges) = outer.iter().map(|s| match *s {
        ProfileSegment::Line { start,end } => Some([start,end]),
        _ => None,
    }).collect::<Option<Vec<_>>>() else { return Ok(None); };
    let n = edges.len();
    if n < 3 || (0..n).any(|i| edges[i][1] != edges[(i+1)%n][0]) {
        return Ok(None);
    }
    // The owned planar ring is already simple by native face validation.
    // Its nonzero turns must all have the same winding for convexity.
    let mut winding = 0;
    let mut corners = Vec::new();
    for (i,&[a,b]) in edges.iter().enumerate() {
        let c = edges[(i+1)%n][1];
        let turn = pull_form([a,b],a,c,LinearForm::Across)?;
        let sign = if turn.hi > 0. { 1 } else if turn.lo < 0. { -1 } else { 0 };
        if sign == 0 { continue; }
        if winding != 0 && winding != sign { return Ok(None); }
        winding = sign;
        corners.push(b);
    }
    if corners.len() < 3 { return Ok(None); }
    let tol = projection.tolerance;
    let at = |t:f64| {
        if t == 1. { source[1] } else { add(source[0],mul(sub(source[1],source[0]),t)) }
    };
    // A point of the convex face is either interior, in an edge's outward
    // normal strip, or in a vertex's normal cone. The last case has a
    // constant nearest point: it contributes no line segment.
    let mut spans = Vec::new();
    let mut interior = [0.,1.];
    for i in 0..corners.len() {
        let [a,b] = [corners[i],corners[(i+1)%corners.len()]];
        let forms = |origin, form| -> R<[Iv;2]> {
            Ok([pull_form([a,b],origin,source[0],form)?,pull_form([a,b],origin,source[1],form)?])
        };
        let mut inward = forms(a,LinearForm::Across)?;
        if winding < 0 { inward = inward.map(negate); }
        clip_pull_span(&mut interior,inward,length,tol)?;
        if inward.iter().all(|s| s.lo == 0. && s.hi == 0.) { continue; }
        let mut edge = [0.,1.];
        clip_pull_span(&mut edge,inward.map(negate),length,tol)?;
        if edge[0] >= edge[1] { continue; }
        clip_pull_span(&mut edge,forms(a,LinearForm::Along)?,length,tol)?;
        clip_pull_span(&mut edge,forms(b,LinearForm::Along)?.map(negate),length,tol)?;
        if edge[0] >= edge[1] { continue; }
        let delta = sub(b,a);
        let scale = delta[0].abs().max(delta[1].abs());
        let direction = delta.map(|v| v/scale);
        let square = dot(direction,direction);
        let foot = |t| {
            let along = (dot(sub(at(t),a),direction)/square)/scale;
            if along <= 0. { a } else if along >= 1. { b } else { add(a,mul(delta,along)) }
        };
        spans.push((edge[0],edge.map(foot),true));
    }
    if interior[0] < interior[1] { spans.push((interior[0],interior.map(at),false)); }
    spans.retain(|(_, [a,b], _)| dist(*a,*b) > tol);
    spans.sort_by(|a,b| a.0.total_cmp(&b.0));
    if spans.is_empty() {
        return Err(unavailable("the closest locus on the picked face collapses to a point"));
    }
    for i in 1..spans.len() {
        let (end,start) = (spans[i-1].1[1],spans[i].1[0]);
        if dist(end,start) > tol {
            return Err(unavailable("closest planar spans cannot share their junction at model precision"));
        }
        // The closest map of a convex region is continuous, including
        // vertex dwell. Keep the boundary foot at interior/edge junctions.
        let joint = if spans[i].2 { start } else { end };
        spans[i-1].1[1] = joint;
        spans[i].1[0] = joint;
    }
    let lift = |uv: Uv| projection.lift(uv,Vec3::new(uv[0],uv[1],0.));
    Ok(Some(spans.into_iter().map(|(_, [a,b], _)| Ok([lift(a)?,lift(b)?]))
        .collect::<R<Vec<_>>>()?))
}

/// Affine projection of a positive-weight clamped rational spline, restricted
/// to the actual finite line and circular-arc trims. The bool denotes the entire source domain.
pub fn project_nurbs_to_planar_face(
    body: &BrepBodyV2,
    id: &FaceId,
    source: &NurbsCurve,
    direction: Option<Vec3>,
    tolerance: f64,
) -> R<(Vec<NurbsCurve>, bool)> {
    source.validate()?;
    if source.degree == 0 {
        return Err(unavailable("a degree-zero source has no continuous linework to project"));
    }
    let (face, frame) = planar_face(body, id)?;
    let projection = Projection::new(body.placement, frame, direction, tolerance)?;
    let mut projected = source.clone();
    let mut chart = Vec::with_capacity(projected.control_points.len());
    let mut plane_error = 0_f64;
    for pole in &mut projected.control_points {
        let origin = projection.local(pole.pos)?;
        pole.pos = projection.lift(projection.hit(origin)?, origin)?;
        let p = projection.local(pole.pos)?;
        chart.push([p.x, p.y]);
        plane_error = plane_error.max(p.z.abs());
    }
    let trim_tol = tolerance - plane_error;
    if trim_tol <= 0. {
        return Err(unavailable("the projected spline exceeds the face-plane precision"));
    }
    // Same geometric resolution as a standalone native curve. Coincident
    // endpoints are fine; only a whole pole hull inside this ball is trivial.
    let distinct = |curve: &NurbsCurve| {
        let first = curve.control_points[0].pos;
        curve.control_points[1..].iter().any(|p| first.distance(p.pos) > tolerance)
    };
    if !distinct(&projected) {
        return Err(unavailable("the projected spline collapses at model tolerance"));
    }
    let ranges = param_trim::ranges(&projected, &chart, &rings(body, face)?, trim_tol)?;
    let (start, end) = projected.domain();
    if ranges.as_slice() == [[start, end]] {
        return Ok((vec![projected], true));
    }
    let mut pieces = ranges.into_iter().map(|[a,b]| projected.subcurve(a,b).map_err(Into::into))
        .collect::<R<Vec<_>>>()?;
    pieces.retain(distinct);
    if pieces.is_empty() {
        return Err(unavailable("the clipped spline spans collapse at model tolerance"));
    }
    Ok((pieces, false))
}

struct AffineConic {
    center: Uv,
    a: Uv,
    b: Uv,
    sweep: f64,
}

impl AffineConic {
    fn at(&self, t: f64) -> Uv {
        let (s, c) = sin_cos(t);
        add(self.center, add(mul(self.a, c), mul(self.b, s)))
    }

    fn radius_bound(&self) -> f64 {
        let (a, b) = (dot(self.a, self.a), dot(self.b, self.b));
        ((a + b) * 0.5 + ((a - b) * 0.5).hypot(dot(self.a, self.b))).sqrt()
    }

    fn check_inside(&self, rings: &[Vec<ProfileSegment>], model_tol: f64, trim_tol: f64) -> R<()> {
        let major = self.radius_bound();
        if !major.is_finite() || !(cross(self.a, self.b).abs() / major > model_tol) {
            return Err(unavailable("the projected conic collapses at model tolerance"));
        }
        let mut cuts = vec![0., self.sweep];
        for &trim in rings.iter().flatten() {
            self.cuts(trim, trim_tol, &mut cuts)?;
        }
        cuts.sort_by(f64::total_cmp);
        for t in std::iter::once(0.)
            .chain(cuts.windows(2).map(|ab| ab[0] + (ab[1] - ab[0]) * 0.5))
            .chain(std::iter::once(self.sweep))
        {
            if !covers(rings, self.at(t), trim_tol)? {
                return Err(unavailable("the conic does not stay inside the picked face trim"));
            }
        }
        Ok(())
    }

    fn cuts(&self, trim: ProfileSegment, tol: f64, cuts: &mut Vec<f64>) -> R<()> {
        let mut add_angle = |t: f64| {
            let t = t.rem_euclid(TAU);
            if t < self.sweep && trim.contains(self.at(t), tol) {
                cuts.push(t);
            }
        };
        match trim {
            ProfileSegment::Line { start, end } => {
                let edge = mul(sub(end, start), 1. / dist(end, start));
                let (a, b) = (cross(edge, self.a), cross(edge, self.b));
                let radius = a.hypot(b);
                let level = -cross(edge, sub(self.center, start));
                if radius > 0. && level.abs() <= radius + tol {
                    let phase = b.atan2(a);
                    let offset = (level / radius).clamp(-1., 1.).acos();
                    add_angle(phase - offset);
                    add_angle(phase + offset);
                }
            }
            ProfileSegment::Arc { center, radius, .. } => {
                if (dist(self.center, center) - radius).abs() > self.radius_bound() + tol {
                    return Ok(());
                }
                // Reuse the circle-circle contact solver when the projected
                // axes retain their circular relationship to model precision.
                let sign = cross(self.a, self.b).signum();
                if dist(self.b, mul([-self.a[1], self.a[0]], sign)) > tol * 0.25 {
                    return Err(unavailable("an elliptic result meeting a curved trim needs conic trim intersection"));
                }
                let start_angle = self.a[1].atan2(self.a[0]);
                let circular = ProfileSegment::Arc {
                    center: self.center, radius: norm(self.a), start_angle, sweep_angle: sign * self.sweep,
                };
                for q in contacts(circular, trim, tol) {
                    let d = sub(q, self.center);
                    add_angle((d[1].atan2(d[0]) - start_angle) * sign);
                }
            }
        }
        Ok(())
    }
}

fn project_rational_conic(
    body: &BrepBodyV2,
    face: &Face,
    projection: &Projection,
    curve: &NurbsCurve,
) -> R<NurbsCurve> {
    let unsupported = || unavailable("the rational spline is not a certified affine conic");
    // Same degree, positive weights and basis as native Ellipse. Merely
    // matching the weights/knots does not certify that the spline is a conic.
    let unit = NurbsCurve::circle_on_plane(Plane::xy(), 1.)
        .map_err(|_| unsupported())?;
    if !curve.closed || curve.degree != unit.degree || curve.knots != unit.knots
        || curve.control_points.len() != unit.control_points.len()
        || curve.control_points.first() != curve.control_points.last()
        || !curve.control_points.iter().zip(&unit.control_points).all(|(a, b)| a.weight == b.weight)
    {
        return Err(unsupported());
    }
    let identify = |points: &[Vec3], planar: bool| -> R<(Vec3, Vec3, Vec3, f64)> {
        let flatten = |p: Vec3| if planar { Vec3::new(p.x, p.y, 0.) } else { p };
        let center = flatten(points[0].lerp(points[4], 0.5));
        let a = flatten((points[0] - points[4]) * 0.5);
        let b = flatten((points[2] - points[6]) * 0.5);
        let mut error = 0_f64;
        for (&actual, reference) in points.iter().zip(&unit.control_points) {
            let error_at_pole = actual.distance(center + a * reference.pos.x + b * reference.pos.y);
            if !error_at_pole.is_finite() {
                return Err(unsupported());
            }
            error = error.max(error_at_pole);
        }
        Ok((center, a, b, error))
    };
    let tolerance = projection.tolerance;
    let local = curve.control_points.iter().map(|p| projection.local(p.pos)).collect::<R<Vec<_>>>()?;
    let (_, _, _, source_error) = identify(&local, false)?;
    if source_error > tolerance {
        return Err(unsupported());
    }
    // Publish the affine image of the actual poles, retaining their weights
    // and knots. Certify the coordinates that will be persisted, not an
    // earlier chart net that has yet to round-trip through world coordinates.
    let mut result = curve.clone();
    let mut chart = Vec::with_capacity(local.len());
    for (pole, origin) in result.control_points.iter_mut().zip(local) {
        pole.pos = projection.lift(projection.hit(origin)?, origin)?;
        chart.push(projection.local(pole.pos)?);
    }
    let (center, a, b, chart_error) = identify(&chart, true)?;
    // Positive rational basis coefficients form a partition of unity: the
    // largest pole residual bounds the entire curve's deviation from the
    // reference. Reserve that measured error in the trim tolerance.
    let trim_tol = tolerance - chart_error;
    if trim_tol <= 0. {
        return Err(unavailable("the projected rational conic exceeds model precision"));
    }
    AffineConic { center: [center.x, center.y], a: [a.x, a.y], b: [b.x,b.y], sweep: TAU }
        .check_inside(&rings(body, face)?, tolerance, trim_tol)?;
    Ok(result)
}

fn unit_projected_arc(sweep: f64) -> R<NurbsCurve> {
    // Keep the standard at-most-quarter-turn segmentation but evaluate the
    // original radians without the host arc constructor's degree round-trip.
    let spans = ((sweep.to_degrees() / 90.).ceil() as usize).max(1);
    let mut controls = vec![ControlPoint::unweighted(Vec3::unit_x())];
    let mut knots = vec![0., 0., 0.];
    let mut start = 0.;
    for i in 1..=spans {
        let t = i as f64 / spans as f64;
        let end = sweep * t;
        let half = (end-start)*0.5;
        let (_, weight) = sin_cos(half);
        let (s, c) = sin_cos(start+half);
        let (ey, ex) = sin_cos(end);
        // The middle pole is the tangent intersection. Even when the
        // sweep is tiny it retains the authored span, not a point fit.
        controls.push(ControlPoint::new(Vec3::new(c/weight, s/weight, 0.), weight));
        controls.push(ControlPoint::unweighted(Vec3::new(ex, ey, 0.)));
        knots.extend([t,t]);
        start = end;
    }
    knots.push(1.);
    NurbsCurve::new(2, knots, controls, false)
        .map_err(|_| unavailable("the conic has no representable rational span"))
}

/// The complete affine image of an analytic circle/arc/ellipse that stays
/// inside the selected face. The unit rational conic's knots and weights are
/// unchanged by projection; no sampling or curve fitting creates its poles.
pub fn project_conic_to_planar_face(
    body: &BrepBodyV2,
    id: &FaceId,
    source: &Curve3D,
    direction: Option<Vec3>,
    tolerance: f64,
) -> R<NurbsCurve> {
    let (face, frame) = planar_face(body, id)?;
    let projection = Projection::new(body.placement, frame, direction, tolerance)?;
    let (basis, radii, start, sweep, closed) = match source {
        Curve3D::Circle { frame, radius } => (*frame, [*radius; 2], 0., TAU, true),
        Curve3D::Arc { frame, radius, angles } => {
            let sweep = angles.max - angles.min;
            if !(sweep > 0. && sweep < TAU) {
                return Err(unavailable("arc expects an increasing interval shorter than one turn"));
            }
            (*frame, [*radius; 2], angles.min, sweep, false)
        }
        Curve3D::Ellipse { frame, radius_x, radius_y } => (*frame, [*radius_x, *radius_y], 0., TAU, true),
        Curve3D::NurbsCurve { curve } => return project_rational_conic(body, face, &projection, curve),
        _ => return Err(unavailable("pick an exact line or analytic conic")),
    };
    let (s, c) = if start == 0. { (start, 1.) } else { sin_cos(start) };
    let x = projection.vector(basis.x_axis * radii[0]);
    let y = projection.vector(basis.y_axis * radii[1]);
    let (u, v) = (x * c + y * s, y * c - x * s);
    let origin = projection.local(basis.origin)?;
    let conic = AffineConic {
        center: projection.hit(origin)?,
        a: projection.hit(u)?,
        b: projection.hit(v)?,
        sweep,
    };
    conic.check_inside(&rings(body, face)?, tolerance, tolerance)?;

    let mut result = if closed {
        NurbsCurve::circle_on_plane(Plane::xy(), 1.)
            .map_err(|_| unavailable("the conic has no representable rational span"))?
    } else {
        unit_projected_arc(sweep)?
    };
    for pole in &mut result.control_points {
        let (a, b) = (pole.pos.x, pole.pos.y);
        let uv = add(conic.center, add(mul(conic.a, a), mul(conic.b, b)));
        pole.pos = projection.lift(uv, origin + u * a + v * b)?;
    }
    let start = result.control_points[0].pos;
    if !result.control_points[1..].iter().any(|p| p.pos.distance(start) > tolerance) {
        return Err(unavailable("the projected arc span collapses at model tolerance"));
    }
    Ok(result)
}

// The same contact and interval classification is used on a surface's
// parameter chart. The query segment can extend beyond either boundary.
fn trim_intervals(
    rings: &[Vec<ProfileSegment>],
    a: Uv,
    b: Uv,
    length: f64,
    tolerance: f64,
) -> R<Vec<[f64; 2]>> {
    let line = ProfileSegment::Line { start: a, end: b };
    let unit = mul(sub(b, a), 1. / length);
    let at = |s| if s == length { b } else { add(a, mul(unit, s)) };

    // Every open span between actual trim crossings has one region class.
    // Boundary contacts do not become sample points in the saved curve.
    let mut cuts = vec![0., length];
    for &trim in rings.iter().flatten() {
        cuts.extend(
            contacts(line, trim, tolerance)
                .into_iter()
                .map(|uv| dot(sub(uv, a), unit).clamp(0., length)),
        );
    }
    cuts.sort_by(f64::total_cmp);
    let mut ranges: Vec<[f64; 2]> = Vec::new();
    for cut in cuts.windows(2).filter(|s| s[1] > s[0]) {
        if !covers(rings, at(cut[0] + (cut[1] - cut[0]) * 0.5), tolerance)? {
            continue;
        }
        if let Some(last) = ranges
            .last_mut()
            .filter(|last| cut[0] - last[1] <= tolerance)
        {
            last[1] = cut[1];
        } else {
            ranges.push([cut[0], cut[1]]);
        }
    }
    ranges.retain(|[start, end]| end - start > tolerance);
    Ok(ranges)
}

pub(in crate::brep::v2) fn chart_spans(
    body: &BrepBodyV2,
    face: &Face,
    a: Uv,
    b: Uv,
) -> R<Vec<(Uv, Uv)>> {
    let length = dist(a, b);
    if length <= 1e-12 {
        return Ok(vec![]);
    }
    let (u, v) = (face.domain.u, face.domain.v);
    let trims = if face.outer_loop.is_some() {
        rings(body, face)?
    } else {
        let p = [
            [u.min, v.min],
            [u.max, v.min],
            [u.max, v.max],
            [u.min, v.max],
        ];
        vec![(0..4)
            .map(|i| ProfileSegment::Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect()]
    };
    let at = |s| {
        let q = if s == length {
            b
        } else {
            add(a, mul(sub(b, a), s / length))
        };
        [q[0].clamp(u.min, u.max), q[1].clamp(v.min, v.max)]
    };
    Ok(trim_intervals(&trims, a, b, length, 1e-12)?
        .into_iter()
        .map(|[x, y]| (at(x), at(y)))
        .collect())
}

#[test]
fn chart_line_across_round_skylight() {
    let p = [[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
    let outer = (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect();
    let hole = vec![ProfileSegment::Arc {
        center: [5., 5.],
        radius: 2.,
        start_angle: 0.,
        sweep_angle: -std::f64::consts::TAU,
    }];
    let spans = trim_intervals(&[outer, hole], [-1., 5.], [11., 5.], 12., 1e-12).unwrap();
    assert_eq!(spans, vec![[1., 4.], [8., 11.]]);
}
