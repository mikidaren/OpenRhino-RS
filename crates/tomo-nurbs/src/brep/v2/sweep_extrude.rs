//! Exact planar regions and translated prisms. Input rings are expressed in
//! an orthonormal construction frame; either winding is accepted. Segment
//! endpoints must meet within the supplied absolute model tolerance.
use super::*;
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};
#[path = "project_pull_plane.rs"]
mod project_pull_plane;
pub(super) use project_pull_plane::chart_spans;
pub use project_pull_plane::{
    project_conic_to_planar_face, project_line_spans_to_planar_face, project_line_to_planar_face,
    project_line_to_cylindrical_face, project_nurbs_to_planar_face,
    CylinderProjectionBranch, CylinderProjectionPiece,
};

#[path = "sweep_profile_to_plane.rs"]
mod profile_to_plane;
pub use profile_to_plane::create_extrude_profile_to_plane;

type Uv = [f64; 2];
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub enum ProfileSegment {
    Line {
        start: Uv,
        end: Uv,
    },
    /// Signed sweep in radians. A single whole-circle ring is split exactly
    /// at its antipode to give the loop distinct stable vertices.
    Arc {
        center: Uv,
        radius: f64,
        start_angle: f64,
        sweep_angle: f64,
    },
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanarProfile {
    pub frame: Plane,
    pub outer: Vec<ProfileSegment>,
    pub holes: Vec<Vec<ProfileSegment>>,
}
type R<T> = Result<T, BrepV2Error>;
fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "profile",
        reason: reason.into(),
    }
}
fn unstable(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: "planar profile",
        reason: reason.into(),
    }
}
fn add(a: Uv, b: Uv) -> Uv {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: Uv, b: Uv) -> Uv {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: Uv, t: f64) -> Uv {
    [a[0] * t, a[1] * t]
}
fn dot(a: Uv, b: Uv) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: Uv, b: Uv) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn norm(a: Uv) -> f64 {
    a[0].hypot(a[1])
}
fn dist(a: Uv, b: Uv) -> f64 {
    norm(sub(a, b))
}
fn circ(c: Uv, r: f64, a: f64) -> Uv {
    add(c, [r * a.cos(), r * a.sin()])
}
fn range(a: f64, b: f64) -> ParameterRange {
    ParameterRange {
        min: a.min(b),
        max: a.max(b),
    }
}
fn orient(f: bool) -> Orientation {
    if f {
        Orientation::Forward
    } else {
        Orientation::Reversed
    }
}
fn finite(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|v| v.is_finite())
}
fn maxabs(p: Vec3) -> f64 {
    p.x.abs().max(p.y.abs()).max(p.z.abs())
}

impl ProfileSegment {
    pub(super) fn at(self, t: f64) -> Uv {
        match self {
            Self::Line { start, end } => add(start, mul(sub(end, start), t)),
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => circ(center, radius, start_angle + sweep_angle * t),
        }
    }
    fn reverse(self) -> Self {
        match self {
            Self::Line { start, end } => Self::Line {
                start: end,
                end: start,
            },
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => Self::Arc {
                center,
                radius,
                start_angle: start_angle + sweep_angle,
                sweep_angle: -sweep_angle,
            },
        }
    }
    pub(super) fn twice_area(self, origin: Uv) -> f64 {
        let a = sub(self.at(0.), origin);
        let b = sub(self.at(1.), origin);
        match self {
            Self::Line { .. } => cross(a, b),
            Self::Arc {
                radius,
                sweep_angle,
                ..
            } => cross(a, b) + radius * radius * (sweep_angle - sweep_angle.sin()),
        }
    }
    fn check(self, tol: f64) -> R<()> {
        let (valid, scale) = match self {
            Self::Line { start, end } => (
                start.iter().chain(&end).all(|x| x.is_finite()) && dist(start, end) > tol,
                norm(start).max(norm(end)),
            ),
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                if radius.is_finite() && radius > 0. && sweep_angle.abs() >= TAU - tol / radius {
                    return Err(unstable(
                        "full-turn or multi-turn arc: split the circle at distinct vertices",
                    ));
                }
                (
                    center.iter().all(|x| x.is_finite())
                        && radius.is_finite()
                        && radius > tol
                        && start_angle.is_finite()
                        && sweep_angle.is_finite()
                        && dist(self.at(0.), self.at(1.)) > tol,
                    norm(center) + radius * (1. + start_angle.abs()),
                )
            }
        };
        if !valid {
            return Err(invalid("nonfinite or collapsed segment"));
        }
        if scale * 128. * f64::EPSILON >= tol {
            return Err(unstable("model coordinates exceed requested precision"));
        }
        Ok(())
    }
    fn contains(self, p: Uv, tol: f64) -> bool {
        match self {
            Self::Line { start, end } => {
                let d = sub(end, start);
                let s = dot(sub(p, start), d) / dot(d, d);
                dist(p, add(start, mul(d, s.clamp(0., 1.)))) <= tol
            }
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                let d = sub(p, center);
                let a = d[1].atan2(d[0]);
                let t = ((a - start_angle) * sweep_angle.signum()).rem_euclid(TAU);
                (norm(d) - radius).abs() <= tol
                    && (t <= sweep_angle.abs() + tol / radius || TAU - t <= tol / radius)
            }
        }
    }
    pub(super) fn bounds(self) -> (Uv, Uv) {
        let (a, b) = (self.at(0.), self.at(1.));
        let mut lo = [a[0].min(b[0]), a[1].min(b[1])];
        let mut hi = [a[0].max(b[0]), a[1].max(b[1])];
        if let Self::Arc {
            center,
            radius,
            start_angle,
            sweep_angle,
        } = self
        {
            for i in 0..4 {
                let angle = (i as f64) * PI / 2.;
                if ((angle - start_angle) * sweep_angle.signum()).rem_euclid(TAU)
                    <= sweep_angle.abs()
                {
                    let q = circ(center, radius, angle);
                    for k in 0..2 {
                        lo[k] = lo[k].min(q[k]);
                        hi[k] = hi[k].max(q[k]);
                    }
                }
            }
        }
        (lo, hi)
    }
    fn pcurve(self, forward: bool) -> PCurve2D {
        match self {
            Self::Line { start, end } => uvline(start, end, forward),
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => PCurve2D::Arc {
                center,
                radius,
                angles: range(start_angle, start_angle + sweep_angle),
                reversed: (sweep_angle < 0.) == forward,
            },
        }
    }
    fn curve(self, f: Plane) -> (Curve3D, ParameterRange) {
        match self {
            Self::Line { start, end } => (
                Curve3D::Line {
                    start: f.point_at(start[0], start[1]),
                    end: f.point_at(end[0], end[1]),
                },
                range(0., 1.),
            ),
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                let sign = sweep_angle.signum();
                let frame = Plane {
                    origin: f.point_at(center[0], center[1]),
                    y_axis: f.y_axis * sign,
                    normal: f.normal * sign,
                    ..f
                };
                let angles = range(sign * start_angle, sign * (start_angle + sweep_angle));
                (
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    },
                    angles,
                )
            }
        }
    }
}
fn uvline(a: Uv, b: Uv, forward: bool) -> PCurve2D {
    let (start, end) = if forward { (a, b) } else { (b, a) };
    PCurve2D::Line {
        start,
        end,
        domain: range(0., 1.),
    }
}

// Intersections of the analytic supports, trimmed back to both segments.
// Endpoints are always considered, including boundary tangencies and overlap.
// For coincident circles an overlap either contains an endpoint of one arc
// in the other's interior, or the arcs have identical endpoints and midpoint.
fn contacts(a: ProfileSegment, b: ProfileSegment, t: f64) -> Vec<Uv> {
    use ProfileSegment::*;
    let mut q = vec![a.at(0.), a.at(1.), b.at(0.), b.at(1.), a.at(0.5), b.at(0.5)];
    match (a, b) {
        (Line { start: p, end }, Line { start: r, end: s }) => {
            let v = sub(end, p);
            let w = sub(s, r);
            let den = cross(v, w);
            if den != 0. {
                q.push(add(p, mul(v, cross(sub(r, p), w) / den)));
            }
        }
        (
            Line { start: p, end },
            Arc {
                center: c,
                radius: r,
                ..
            },
        )
        | (
            Arc {
                center: c,
                radius: r,
                ..
            },
            Line { start: p, end },
        ) => {
            let u = mul(sub(end, p), 1. / dist(p, end));
            let d = sub(c, p);
            let h = cross(u, d).abs();
            if h <= r + t {
                let foot = add(p, mul(u, dot(d, u)));
                let x = ((r - h).max(0.) * (r + h)).sqrt();
                q.push(add(foot, mul(u, x)));
                q.push(sub(foot, mul(u, x)));
            }
        }
        (
            Arc {
                center: c,
                radius: r,
                ..
            },
            Arc {
                center: k,
                radius: s,
                ..
            },
        ) => {
            let d = dist(c, k);
            if d > 0. && d <= r + s + t && d + t >= (r - s).abs() {
                let u = mul(sub(k, c), 1. / d);
                let along = 0.5 * (d + (r - s) * (r + s) / d);
                let base = add(c, mul(u, along));
                let h = ((r - along.abs()).max(0.) * (r + along.abs())).sqrt();
                let off = mul([-u[1], u[0]], h);
                q.push(add(base, off));
                q.push(sub(base, off));
            }
        }
    }
    q.into_iter()
        .filter(|p| a.contains(*p, t) && b.contains(*p, t))
        .collect()
}

// Classify by an analytic ray deliberately rotated away from all vertex
// heights and circle tangencies. On ambiguous inputs refuse, never nudge
// an intersection across the boundary or replace the arc by chords.
fn inside(ring: &[ProfileSegment], p: Uv, tol: f64) -> R<bool> {
    for trial in 0..64 {
        let a = trial as f64 * 2.399963229728653;
        let dir = [a.cos(), a.sin()];
        let perp = [-dir[1], dir[0]];
        let xy = |q: Uv| [dot(sub(q, p), dir), dot(sub(q, p), perp)];
        let mut hits = 0;
        let mut ok = true;
        for &s in ring {
            let l = xy(s.at(0.));
            let h = xy(s.at(1.));
            if l[1].abs() <= tol || h[1].abs() <= tol {
                ok = false;
                break;
            }
            match s {
                ProfileSegment::Line { .. } => {
                    if (l[1] > 0.) != (h[1] > 0.)
                        && l[0] + (h[0] - l[0]) * (-l[1] / (h[1] - l[1])) > 0.
                    {
                        hits += 1;
                    }
                }
                ProfileSegment::Arc { center, radius, .. } => {
                    let c = xy(center);
                    let d = c[1].abs();
                    if (d - radius).abs() <= tol {
                        ok = false;
                        break;
                    }
                    if d < radius {
                        let dx = ((radius - d) * (radius + d)).sqrt();
                        for x in [c[0] - dx, c[0] + dx] {
                            if x > 0. && s.contains(add(p, mul(dir, x)), tol) {
                                hits += 1;
                            }
                        }
                    }
                }
            }
        }
        if ok {
            return Ok(hits % 2 == 1);
        }
    }
    Err(unstable(
        "could not certify hole containment at this tolerance",
    ))
}

/// Certify closure, winding-normalizability, pairwise disjointness, and hole containment.
pub fn validate_profile_rings(profile: &PlanarProfile, tolerance: f64) -> Result<(), BrepV2Error> {
    prepare(profile, tolerance).map(drop)
}

type Box2 = (Uv, Uv);

// Broad phase only. Analytic bounds contain all in-range arc cardinal
// extrema. Pad by two tolerances because a narrow-phase witness may be up
// to one tolerance away from each primitive. Never decide intersection
// or containment from a box overlap.
fn overlap(a: Box2, b: Box2, gap: f64) -> bool {
    (0..2).all(|d| a.0[d] <= b.1[d] + gap && b.0[d] <= a.1[d] + gap)
}
fn candidates(boxes: &[Box2], gap: f64, mut f: impl FnMut(usize, usize) -> R<()>) -> R<()> {
    let mut order: Vec<_> = (0..boxes.len()).collect();
    order.sort_unstable_by(|&a, &b| boxes[a].0[0].total_cmp(&boxes[b].0[0]).then(a.cmp(&b)));
    for (pos, &i) in order.iter().enumerate() {
        for &j in &order[pos + 1..] {
            if boxes[j].0[0] > boxes[i].1[0] + gap {
                break;
            }
            if overlap(boxes[i], boxes[j], gap) {
                f(i.min(j), i.max(j))?;
            }
        }
    }
    Ok(())
}

fn prepare(p: &PlanarProfile, t: f64) -> R<Vec<Vec<ProfileSegment>>> {
    RigidPlacement::try_from(p.frame)?;
    if !(t.is_finite() && t > 0.) {
        return Err(invalid("tolerance must be finite and positive"));
    }
    let mut rings = vec![p.outer.clone()];
    rings.extend(p.holes.iter().cloned());
    for (k, ring) in rings.iter_mut().enumerate() {
        // One complete angular span has no distinguished second vertex.
        // Split its analytic trim exactly at the antipode (never approximate
        // it by a polygon or close a merely near-full arc).
        if let [ProfileSegment::Arc {
            center,
            radius,
            start_angle,
            sweep_angle,
        }] = ring.as_slice()
        {
            let (c, r, a, h) = (*center, *radius, *start_angle, *sweep_angle * 0.5);
            if h.abs() == PI {
                *ring = vec![
                    ProfileSegment::Arc {
                        center: c,
                        radius: r,
                        start_angle: a,
                        sweep_angle: h,
                    },
                    ProfileSegment::Arc {
                        center: c,
                        radius: r,
                        start_angle: a + h,
                        sweep_angle: h,
                    },
                ];
            }
        }
        let n = ring.len();
        if n < 2 {
            return Err(invalid("a loop needs at least two trim segments"));
        }
        for (i, &s) in ring.iter().enumerate() {
            s.check(t)?;
            if dist(s.at(1.), ring[(i + 1) % n].at(0.)) > t {
                return Err(invalid("open loop"));
            }
        }
        let boxes: Vec<_> = ring.iter().map(|s| s.bounds()).collect();
        candidates(&boxes, 2. * t, |i, j| {
            let seg = ring[i];
            let shared = |x: Uv| {
                (j == i + 1 && dist(x, seg.at(1.)) <= t)
                    || (i == 0 && j == n - 1 && dist(x, seg.at(0.)) <= t)
            };
            if contacts(seg, ring[j], t).into_iter().any(|q| !shared(q)) {
                return Err(invalid("loop self-intersects or overlaps"));
            }
            Ok(())
        })?;
        let origin = ring[0].at(0.);
        let area2 = ring.iter().map(|s| s.twice_area(origin)).sum::<f64>();
        let perimeter = ring
            .iter()
            .map(|s| match s {
                ProfileSegment::Line { start, end } => dist(*start, *end),
                ProfileSegment::Arc {
                    radius,
                    sweep_angle,
                    ..
                } => radius * sweep_angle.abs(),
            })
            .sum::<f64>();
        if !area2.is_finite() || area2.abs() <= t * perimeter {
            return Err(unstable("loop area vanishes at this tolerance"));
        }
        if (area2 > 0.) != (k == 0) {
            ring.reverse();
            for s in ring {
                *s = s.reverse();
            }
        }
    }
    let gap = 2. * t;
    let boxes: Vec<Vec<Box2>> = rings
        .iter()
        .map(|r| r.iter().map(|s| s.bounds()).collect())
        .collect();
    let hulls: Vec<Box2> = boxes
        .iter()
        .map(|b| {
            let mut hull = b[0];
            for &(lo, hi) in &b[1..] {
                for k in 0..2 {
                    hull.0[k] = hull.0[k].min(lo[k]);
                    hull.1[k] = hull.1[k].max(hi[k]);
                }
            }
            hull
        })
        .collect();
    let separate = |i: usize, j: usize| -> R<()> {
        for (a, &ab) in rings[i].iter().zip(&boxes[i]) {
            if !overlap(ab, hulls[j], gap) {
                continue;
            }
            for (b, &bb) in rings[j].iter().zip(&boxes[j]) {
                if overlap(ab, bb, gap) && !contacts(*a, *b, t).is_empty() {
                    return Err(invalid("loops touch, overlap, or intersect"));
                }
            }
        }
        Ok(())
    };
    for i in 1..rings.len() {
        if !overlap(hulls[0], hulls[i], gap) {
            return Err(invalid("hole outside outer loop"));
        }
        separate(0, i)?;
        if !inside(&rings[0], rings[i][0].at(0.), t)? {
            return Err(invalid("hole outside outer loop"));
        }
    }
    candidates(&hulls[1..], gap, |a, b| {
        let (i, j) = (a + 1, b + 1);
        separate(i, j)?;
        if inside(&rings[i], rings[j][0].at(0.), t)? || inside(&rings[j], rings[i][0].at(0.), t)? {
            return Err(invalid("nested holes"));
        }
        Ok(())
    })?;
    Ok(rings)
}

fn face_id(s: &str) -> FaceId {
    FaceId(s.to_owned())
}
fn edge_id(k: usize, i: usize, level: &str) -> EdgeId {
    EdgeId(format!("{k}:{i}:{level}"))
}
fn vertex_id(k: usize, i: usize, level: usize) -> VertexId {
    VertexId(format!("{k}:{i}:{level}"))
}
fn bounds(r: &[ProfileSegment]) -> SurfaceDomain {
    let (mut lo, mut hi) = r[0].bounds();
    for s in &r[1..] {
        let (a, b) = s.bounds();
        for i in 0..2 {
            lo[i] = lo[i].min(a[i]);
            hi[i] = hi[i].max(b[i]);
        }
    }
    SurfaceDomain {
        u: range(lo[0], hi[0]),
        v: range(lo[1], hi[1]),
    }
}

type Use = (EdgeId, bool, PCurve2D);
struct Builder {
    body: BrepBodyV2,
    uses: std::collections::BTreeMap<EdgeId, Vec<usize>>,
}
impl Builder {
    fn new(id: BodyId, closed: bool) -> R<Self> {
        if id.0.trim().is_empty() {
            return Err(invalid("empty body id"));
        }
        Ok(Self {
            body: BrepBodyV2 {
                schema: BrepSchemaV2::V2,
                id,
                placement: RigidPlacement::try_from(Plane::xy())?,
                shells: vec![Shell {
                    id: ShellId("shell".into()),
                    kind: if closed {
                        ShellKind::Outer
                    } else {
                        ShellKind::Open
                    },
                    faces: vec![],
                }],
                faces: vec![],
                loops: vec![],
                coedges: vec![],
                edges: vec![],
                vertices: vec![],
            },
            uses: Default::default(),
        })
    }
    fn face(
        &mut self,
        id: FaceId,
        surface: Surface3D,
        domain: SurfaceDomain,
        forward: bool,
        rings: Vec<Vec<Use>>,
    ) {
        let mut loops = Vec::new();
        for (k, ring) in rings.into_iter().enumerate() {
            let lid = LoopId(format!("{}/{}", id.0, k));
            let mut coedges = Vec::new();
            for (i, (edge, forward, pcurve)) in ring.into_iter().enumerate() {
                let cid = CoedgeId(format!("{}/{}", lid.0, i));
                self.uses
                    .entry(edge.clone())
                    .or_default()
                    .push(self.body.coedges.len());
                self.body.coedges.push(Coedge {
                    id: cid.clone(),
                    edge,
                    twin: None,
                    orientation: orient(forward),
                    pcurve,
                });
                coedges.push(cid);
            }
            loops.push(lid.clone());
            self.body.loops.push(Loop { id: lid, coedges });
        }
        self.body.shells[0].faces.push(id.clone());
        self.body.faces.push(Face {
            id,
            surface,
            domain,
            orientation: orient(forward),
            outer_loop: loops.first().cloned(),
            inner_loops: loops.into_iter().skip(1).collect(),
        });
    }
    fn finish(mut self, closed: bool) -> R<BrepBodyV2> {
        for ids in self.uses.values() {
            match ids.as_slice() {
                [a, b]
                    if self.body.coedges[*a].orientation != self.body.coedges[*b].orientation =>
                {
                    self.body.coedges[*a].twin = Some(self.body.coedges[*b].id.clone());
                    self.body.coedges[*b].twin = Some(self.body.coedges[*a].id.clone());
                }
                [_] if !closed => {}
                _ => return Err(invalid("inconsistent generated edge incidence")),
            }
        }
        Ok(self.body)
    }
}

/// Open, trimmed analytic plane with ordered outer and inner boundaries.
pub fn create_planar_srf(id: BodyId, profile: &PlanarProfile, tolerance: f64) -> R<BrepBodyV2> {
    build(id, profile, None, tolerance, false)
}
/// Capped translation in body coordinates. Both normal signs and skew
/// displacements are supported; a sweep parallel to the profile is refused.
pub fn create_extrude_profile(
    id: BodyId,
    profile: &PlanarProfile,
    displacement: Vec3,
    tolerance: f64,
) -> R<BrepBodyV2> {
    build(id, profile, Some(displacement), tolerance, false)
}

/// Uncapped side-wall extrusion in body coordinates (always `ShellKind::Open`).
/// Used when extruding curves (open or closed) via Gumball/curve extrude.
pub fn create_extrude_profile_open(
    id: BodyId,
    profile: &PlanarProfile,
    displacement: Vec3,
    tolerance: f64,
) -> R<BrepBodyV2> {
    build_with_caps(id, profile, Some(displacement), tolerance, false, false)
}

/// Private integer-grid path; the admitted profile is already a strictly
/// simple orthogonal XY ring and the positive Z distance is an exact integer.
pub(super) fn create_extrude_cardinal_xy_profile(
    id: BodyId,
    profile: &PlanarProfile,
    height: f64,
    tolerance: f64,
) -> R<BrepBodyV2> {
    build(id, profile, Some(Vec3::new(0., 0., height)), tolerance, true)
}

fn exact_line_to_arc_join(previous: ProfileSegment, next: ProfileSegment) -> Option<Uv> {
    let ProfileSegment::Line { end, .. } = previous else {
        return None;
    };
    let ProfileSegment::Arc {
        center,
        radius,
        start_angle,
        sweep_angle,
    } = next
    else {
        return None;
    };
    // Limit this repair to semicircle transitions. Existing finite quarter
    // arcs and adjacent lines may deliberately keep distinct IEEE endpoints.
    if !radius.is_finite() || radius <= 0. || sweep_angle.abs() != PI {
        return None;
    }
    // Cardinal phases of the canonical arc are analytic identities
    // (not a tolerance test on a nearby arbitrary angle). Keep a line's
    // independently authored endpoint only when it proves the same point.
    let half_pi = std::f64::consts::FRAC_PI_2;
    let (axis, amount) = if start_angle == 0. || start_angle.abs() == TAU {
        (0, radius)
    } else if start_angle.abs() == PI {
        (0, -radius)
    } else if start_angle == half_pi || start_angle == -3. * half_pi {
        (1, radius)
    } else if start_angle == -half_pi || start_angle == 3. * half_pi {
        (1, -radius)
    } else {
        return None;
    };
    let mut point = center;
    let sum = center[axis] + amount;
    let from_amount = sum - center[axis];
    let residual = (center[axis] - (sum - from_amount)) + (amount - from_amount);
    if !sum.is_finite() || residual != 0. {
        return None;
    }
    point[axis] = sum;
    (point == end).then_some(end)
}

fn build(
    id: BodyId,
    profile: &PlanarProfile,
    delta: Option<Vec3>,
    tol: f64,
    exact_cardinal_sides: bool,
) -> R<BrepBodyV2> {
    build_with_caps(id, profile, delta, tol, exact_cardinal_sides, true)
}

fn build_with_caps(
    id: BodyId,
    profile: &PlanarProfile,
    delta: Option<Vec3>,
    tol: f64,
    exact_cardinal_sides: bool,
    capped: bool,
) -> R<BrepBodyV2> {
    let rings = prepare(profile, tol)?;
    let frame = profile.frame;
    let closed = delta.is_some();
    let d = delta.unwrap_or_default();
    if !finite(d) || !d.length().is_finite() {
        return Err(invalid("nonfinite displacement"));
    }
    let h = d.dot(frame.normal);
    if closed && (!h.is_finite() || h.abs() <= tol) {
        return Err(unstable(
            "sweep is tangent to the profile plane or below tolerance",
        ));
    }
    let domain = bounds(&rings[0]);
    let mut b = Builder::new(id, closed && capped)?;
    let levels = if closed { 2 } else { 1 };
    for level in 0..levels {
        let cap = Plane {
            origin: frame.origin + d * (level as f64),
            ..frame
        };
        let forward = !closed || ((level == 1) == (h > 0.));
        let mut cap_loops = Vec::new();
        for (k, ring) in rings.iter().enumerate() {
            let n = ring.len();
            let mut uses = Vec::new();
            for (i, &s) in ring.iter().enumerate() {
                let at =
                    exact_line_to_arc_join(ring[(i + n - 1) % n], s).unwrap_or_else(|| s.at(0.));
                let position = cap.point_at(at[0], at[1]);
                let end = s.at(1.);
                if !finite(position)
                    || maxabs(position).max(maxabs(cap.point_at(end[0], end[1])))
                        * 128.
                        * f64::EPSILON
                        >= tol
                {
                    return Err(unstable("placement exceeds requested precision"));
                }
                let vi = vertex_id(k, i, level);
                let vj = vertex_id(k, (i + 1) % n, level);
                b.body.vertices.push(Vertex {
                    id: vi.clone(),
                    position,
                });
                let (curve, interval) = s.curve(cap);
                let edge = edge_id(k, i, if level == 0 { "base" } else { "top" });
                b.body.edges.push(Edge {
                    id: edge.clone(),
                    start: vi.clone(),
                    end: vj,
                    curve,
                    domain: interval,
                });
                uses.push((edge, forward, s.pcurve(forward)));
                if closed && level == 0 {
                    b.body.edges.push(Edge {
                        id: edge_id(k, i, "rail"),
                        start: vi,
                        end: vertex_id(k, i, 1),
                        curve: Curve3D::Line {
                            start: position,
                            end: position + d,
                        },
                        domain: range(0., 1.),
                    });
                }
            }
            if !forward {
                uses.reverse()
            }
            cap_loops.push(uses);
        }
        if !closed || capped {
            b.face(
                face_id(if level == 0 { "base" } else { "top" }),
                Surface3D::Plane { frame: cap },
                domain,
                forward,
                cap_loops,
            );
        }
    }
    if closed {
        for (k, ring) in rings.iter().enumerate() {
            for (i, &seg) in ring.iter().enumerate() {
                let (curve, interval) = seg.curve(frame);
                let (surface, uv) = match curve {
                    Curve3D::Line { start, end } => {
                        let side = end - start;
                        let (x, normal, w, du, dv) = if exact_cardinal_sides {
                            // A unit side axis is a signed canonical basis
                            // vector, not length × reciprocal(length).
                            let (x, w) = if side.z == 0. && side.y == 0. && side.x != 0. {
                                (Vec3::new(side.x.signum(), 0., 0.), side.x.abs())
                            } else if side.z == 0. && side.x == 0. && side.y != 0. {
                                (Vec3::new(0., side.y.signum(), 0.), side.y.abs())
                            } else {
                                return Err(invalid("whole-millimetre prism side is not cardinal in XY"));
                            };
                            (x, x.cross(Vec3::unit_z()), w, 0., d.z)
                        } else {
                            let x = side.normalize();
                            let normal = x.cross(d).normalize();
                            (x, normal, start.distance(end), d.dot(x), d.dot(normal.cross(x)))
                        };
                        let y = normal.cross(x);
                        let plane = Plane {
                            origin: start,
                            x_axis: x,
                            y_axis: y,
                            normal,
                        };
                        RigidPlacement::try_from(plane)?;
                        (
                            Surface3D::Plane { frame: plane },
                            [[0., 0.], [w, 0.], [w + du, dv], [du, dv]],
                        )
                    }
                    profile => (
                        Surface3D::ExtrudedSurface {
                            profile,
                            displacement: d,
                        },
                        [
                            [interval.min, 0.],
                            [interval.max, 0.],
                            [interval.max, 1.],
                            [interval.min, 1.],
                        ],
                    ),
                };
                let side_domain = SurfaceDomain {
                    u: range(
                        uv.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
                        uv.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
                    ),
                    v: range(
                        uv.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
                        uv.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
                    ),
                };
                let j = (i + 1) % ring.len();
                let ids = [
                    (edge_id(k, i, "base"), true),
                    (edge_id(k, j, "rail"), true),
                    (edge_id(k, i, "top"), false),
                    (edge_id(k, i, "rail"), false),
                ];
                let forward = h > 0.;
                let mut r = Vec::new();
                for (n, (e, f)) in ids.into_iter().enumerate() {
                    r.push((e, f == forward, uvline(uv[n], uv[(n + 1) % 4], forward)))
                }
                if !forward {
                    r.reverse()
                }
                b.face(
                    FaceId(format!("side:{k}:{i}")),
                    surface,
                    side_domain,
                    forward,
                    vec![r],
                );
            }
        }
    }
    b.finish(closed && capped)
}
#[cfg(test)]
#[path = "sweep_extrude_tests.rs"]
mod tests;

#[path = "sweep_curve_walls.rs"]
mod curve_walls;
pub(super) use curve_walls::{certified_wall_delta, certify_wall, sweep_curve_wall, wall_candidate};

/// Author an exact local chart for an existing closed planar line outline.
pub fn closed_polyline_profile(points: &[Vec3], tol: f64) -> R<(RigidPlacement, PlanarProfile)> {
    let points = if points.len() > 1 && points.first() == points.last() {
        &points[..points.len() - 1]
    } else {
        points
    };
    if points.len() < 3 {
        return Err(unsupported("extrude sources", "Choose a planar outline with at least three corners."));
    }
    let origin = points[0];
    let x_axis = (points[1] - origin).normalize();
    let normal = points
        .iter()
        .skip(2)
        .find_map(|p| {
            let cross = x_axis.cross(*p - origin);
            (cross.length() > tol).then(|| cross.normalize())
        })
        .ok_or_else(|| {
            unsupported("extrude sources", "Closed profile is collinear; choose a nondegenerate planar outline.")
        })?;
    let y_axis = normal.cross(x_axis).normalize();
    let placement = RigidPlacement::try_from(Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    })
    .map_err(BrepV2Error::from)?;
    let mut uv = Vec::with_capacity(points.len());
    for &corner in points {
        let p = placement.local_point(corner).map_err(BrepV2Error::from)?;
        // Do not silently project an unrelated non-planar source curve.
        if p.z.abs() > tol
            || placement
                .world_point(Vec3::new(p.x, p.y, 0.))
                .map_err(BrepV2Error::from)?
                .distance(corner)
                > tol
        {
            return Err(unsupported(
                "extrude sources",
                "The closed outline is not planar; choose a planar profile.",
            ));
        }
        uv.push([p.x, p.y]);
    }
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: uv
            .iter()
            .zip(uv.iter().cycle().skip(1))
            .map(|(&start, &end)| ProfileSegment::Line { start, end })
            .collect(),
        holes: vec![],
    };
    Ok((placement, profile))
}

/// Sweep a native circle without adding caps, preserving its rigid chart.
pub fn create_extrude_circle_open(
    id: BodyId, frame: Plane, radius: f64, delta: Vec3, tol: f64,
) -> R<BrepBodyV2> {
    let analytic = || -> R<BrepBodyV2> {
        let placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
        let profile = PlanarProfile {
            frame: Plane::xy(),
            outer: [0., PI].into_iter().map(|start_angle| ProfileSegment::Arc {
                center: [0., 0.], radius, start_angle, sweep_angle: PI,
            }).collect(),
            holes: vec![],
        };
        let f = placement.frame();
        let local = Vec3::new(delta.dot(f.x_axis), delta.dot(f.y_axis), delta.dot(f.normal));
        let mut body = create_extrude_profile_open(id.clone(), &profile, local, tol)?;
        body.placement = placement;
        validate::validate(&body, tol)?;
        Ok(body)
    };
    // Some analytic wall families lack a cold-read certificate. Use the same
    // exact rational conic wall route as the existing native curve extrusion.
    analytic().or_else(|_| create_open_curve_extrude(
        id, crate::nurbs_ellipse(frame, radius, radius).map_err(BrepV2Error::from)?, delta, tol,
    ))
}

pub(super) fn create_open_curve_extrude(
    id: BodyId, curve: crate::NurbsCurve, delta: Vec3, tol: f64,
) -> R<BrepBodyV2> {
    let origin = curve.start_point();
    let profile = curve.translate(-origin);
    let rail = Curve3D::Line {
        start: Vec3::zero(),
        end: delta,
    };
    let mut body = if profile.closed
        || profile.start_point().distance(profile.end_point()) <= tol
    {
        sweep_curve_wall(id, &profile, delta, tol)?
    } else {
        create_sweep1(id.clone(), &rail, &profile, tol)
            .or_else(|_| sweep_curve_wall(id, &profile, delta, tol))?
    };
    body.placement = RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .map_err(BrepV2Error::from)?;
    Ok(body)
}


type EdgeSupport = (Curve3D, ParameterRange);
fn line(a: Vec3, b: Vec3) -> EdgeSupport {
    (Curve3D::Line { start: a, end: b }, range(0., 1.))
}
fn nurbs(c: crate::NurbsCurve) -> EdgeSupport {
    let (a, b) = c.domain();
    (Curve3D::NurbsCurve { curve: c }, range(a, b))
}
fn unsupported(op: &'static str, why: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: op,
        reason: why.into(),
    }
}
fn tol_check(t: f64) -> R<()> {
    if !t.is_finite() || t <= 0. {
        return Err(invalid("tolerance must be finite and positive"));
    }
    Ok(())
}
/// Exact patch with four natural parametric boundaries; no face triangulation
/// or endpoint-only reconstruction of its spatial boundary curves.
pub(crate) fn patch(
    id: BodyId,
    surface: Surface3D,
    domain: SurfaceDomain,
    corners: [Vec3; 4],
    supports: [EdgeSupport; 4],
    tol: f64,
) -> R<BrepBodyV2> {
    let mut b = Builder::new(id, false)?;
    for (i, p) in corners.into_iter().enumerate() {
        if !finite(p) || maxabs(p) * 128. * f64::EPSILON >= tol {
            return Err(unstable("patch coordinates exceed requested precision"));
        }
        b.body.vertices.push(Vertex {
            id: vertex_id(0, i, 0),
            position: p,
        })
    }
    let uv = [
        [domain.u.min, domain.v.min],
        [domain.u.max, domain.v.min],
        [domain.u.max, domain.v.max],
        [domain.u.min, domain.v.max],
    ];
    let mut coedges = vec![];
    for (i, (curve, domain)) in supports.into_iter().enumerate() {
        let j = (i + 1) % 4;
        let (a, z) = if i < 2 { (i, j) } else { (j, i) };
        let edge = edge_id(0, i, "border");
        b.body.edges.push(Edge {
            id: edge.clone(),
            start: vertex_id(0, a, 0),
            end: vertex_id(0, z, 0),
            curve,
            domain,
        });
        coedges.push((edge, i < 2, uvline(uv[i], uv[j], true)));
    }
    b.face(face_id("patch"), surface, domain, true, vec![coedges]);
    b.finish(false)
}
fn certified_spline(c: &crate::NurbsCurve, tol: f64, op: &'static str) -> R<()> {
    tol_check(tol)?;
    c.validate()?;
    let p = c.degree;
    let n = c.control_points.len();
    let (a, b) = c.domain();
    // On a rational Bézier span with positive weights, the projective
    // derivative is a nonnegative combination of p_j-p_i (i<j):
    // B_j/B_i is increasing for Bernstein basis functions j>i. Cones
    // containing every adjacent forward difference therefore bound tangent
    // directions on the complete span, independently of parameter speed.
    // Multi-span general positive weights are not yet certified here.
    let weighted = c.control_points.iter().any(|x| x.weight != 1.);
    if c.closed
        || p == 0
        || c.knots[..=p].iter().any(|x| *x != a)
        || c.knots[n..].iter().any(|x| *x != b)
        || (weighted && c.degree + 1 != n)
        || !((b - a).is_finite())
        || c.knots
            .windows(2)
            .any(|k| k[1] > k[0] && k[1] - k[0] < 1e-100)
    {
        return Err(unsupported(
            op,
            "requires an open clamped B-spline or positive-weight single-span rational Bézier with resolvable knots",
        ));
    }
    let wmin = c
        .control_points
        .iter()
        .map(|x| x.weight)
        .fold(f64::INFINITY, f64::min);
    let wmax = c
        .control_points
        .iter()
        .map(|x| x.weight)
        .fold(0f64, f64::max);
    let extent = c
        .control_points
        .iter()
        .map(|x| maxabs(x.pos))
        .fold(0f64, f64::max);
    if wmin < 1e-100
        || wmax > 1e100
        || extent > 1e100
        || (wmax / wmin) * extent * 128. * f64::EPSILON >= tol
    {
        return Err(unstable(
            "rational control net exceeds numerical precision budget",
        ));
    }
    if c.knots[p + 1..n].windows(p + 1).any(|w| w[0] == w[p]) {
        return Err(unsupported(op, "discontinuous interior knot"));
    }
    if c.control_points
        .iter()
        .any(|x| maxabs(x.pos) * 128. * f64::EPSILON >= tol)
    {
        return Err(unstable("control polygon exceeds requested precision"));
    }
    Ok(())
}
fn straight(c: &crate::NurbsCurve, t: f64, op: &'static str) -> R<(Vec3, Vec3)> {
    certified_spline(c, t, op)?;
    if c.degree != 1 || c.control_points.len() != 2 {
        return Err(unsupported(op, "requires a single straight span"));
    }
    let (a, b) = (c.control_points[0].pos, c.control_points[1].pos);
    if a.distance(b) <= t {
        return Err(unstable("zero-length rail or section"));
    }
    Ok((a, b))
}
fn strictly_monotone(c: &crate::NurbsCurve, axis: Vec3, t: f64) -> bool {
    c.control_points
        .windows(2)
        .all(|v| (v[1].pos - v[0].pos).dot(axis) > t)
}
/// Injective, non-degenerate portion of a revolution of a monotone profile.
/// Distinct heights separate the circular orbits; the entire control hull
/// must stay off-axis. A whole turn shares one seam edge with opposing UV trims.
pub fn create_revolve(
    id: BodyId,
    profile: &crate::NurbsCurve,
    origin: Vec3,
    axis: Vec3,
    angle: f64,
    tol: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "revolve";
    certified_spline(profile, tol, OP)?;
    if !finite(origin)
        || !finite(axis)
        || axis.length() == 0.
        || !axis.length().is_finite()
        || !angle.is_finite()
    {
        return Err(invalid("nonfinite axis/angle or zero axis"));
    }
    if angle == 0. || angle.abs() > TAU {
        return Err(unstable("zero or repeated turn"));
    }
    let n = axis.normalize() * angle.signum();
    let a = angle.abs();
    let (u0, u1) = profile.domain();
    let p = profile.start_point();
    let q = profile.end_point();
    let perp = |v: Vec3| {
        let d = v - origin;
        d - n * d.dot(n)
    };
    validate_revolution_profile(profile, origin, n, a, tol)?;
    let rotated = profile.rotate_axis(origin, n, a.to_degrees());
    let corners = [p, q, rotated.end_point(), rotated.start_point()];
    let rail = |p: Vec3| -> R<EdgeSupport> {
        let x = perp(p).normalize();
        let frame = Plane {
            origin: origin + n * (p - origin).dot(n),
            x_axis: x,
            y_axis: n.cross(x),
            normal: n,
        };
        RigidPlacement::try_from(frame)?;
        let angles = range(0., a);
        let radius = perp(p).length();
        let support = if a == TAU {
            Curve3D::Circle { frame, radius }
        } else {
            Curve3D::Arc {
                frame,
                radius,
                angles,
            }
        };
        Ok((support, angles))
    };
    let base = nurbs(profile.clone());
    let domain = SurfaceDomain {
        u: range(u0, u1),
        v: range(0., a),
    };
    let surface = Surface3D::RevolvedSurface {
        profile: base.0.clone(),
        axis_origin: origin,
        axis_direction: n,
    };
    if a == TAU {
        let mut b = Builder::new(id, false)?;
        let (left, right) = (vertex_id(0, 0, 0), vertex_id(0, 1, 0));
        for (id, position) in [(left.clone(), p), (right.clone(), q)] {
            if !finite(position) || maxabs(position) * 128. * f64::EPSILON >= tol {
                return Err(unstable("belt coordinates exceed requested precision"));
            }
            b.body.vertices.push(Vertex { id, position });
        }
        let seam = EdgeId("seam".into());
        let start = EdgeId("start-circle".into());
        let end = EdgeId("end-circle".into());
        for (id, (curve, interval), start, end) in [
            (seam.clone(), base, left.clone(), right.clone()),
            (start.clone(), rail(p)?, left.clone(), left),
            (end.clone(), rail(q)?, right.clone(), right),
        ] {
            b.body.edges.push(Edge {
                id,
                start,
                end,
                curve,
                domain: interval,
            });
        }
        b.face(
            face_id("belt"),
            surface,
            domain,
            true,
            vec![vec![
                (seam.clone(), true, uvline([u0, 0.], [u1, 0.], true)),
                (end, true, uvline([u1, 0.], [u1, TAU], true)),
                (seam, false, uvline([u1, TAU], [u0, TAU], true)),
                (start, false, uvline([u0, TAU], [u0, 0.], true)),
            ]],
        );
        return b.finish(false);
    }
    patch(
        id,
        surface,
        domain,
        corners,
        [base, rail(q)?, nurbs(rotated), rail(p)?],
        tol,
    )
}
/// Certifies that each curve parameter has a distinct circular orbit and
/// that the angular interval has no alias except the declared full seam.
/// Persisted-geometry consumers must independently check edge/trim lifts.
pub(super) fn validate_revolution_profile(
    profile: &crate::NurbsCurve,
    origin: Vec3,
    n: Vec3,
    a: f64,
    tol: f64,
) -> Result<(), BrepV2Error> {
    const OP: &str = "revolve";
    certified_spline(profile, tol, OP)?;
    if !finite(origin)
        || !finite(n)
        || (n.dot(n) - 1.).abs() > 128. * f64::EPSILON
        || !a.is_finite()
        || a <= 0.
        || a > TAU
    {
        return Err(unstable("invalid rotation axis, angle or repeated turn"));
    }
    // A distant axis can erase model-local metres in origin+rotated(p−origin)
    // even though every stored seam vertex itself is small. Bound the full
    // orbit arithmetic before emitting either the partial or the periodic
    // chart. A tolerance below that roundoff budget is not certifiable.
    let orbit_scale = maxabs(origin)
        + profile
            .control_points
            .iter()
            .map(|cp| maxabs(cp.pos - origin))
            .fold(0f64, f64::max);
    if !orbit_scale.is_finite() || orbit_scale * 128. * f64::EPSILON >= tol {
        return Err(unstable(
            "rotation axis and profile exceed the orbit precision budget",
        ));
    }
    let p = profile.start_point();
    let perp = |v: Vec3| {
        let d = v - origin;
        d - n * d.dot(n)
    };
    let e = perp(p).normalize();
    let rmin = profile
        .control_points
        .iter()
        .map(|cp| perp(cp.pos).dot(e))
        .fold(f64::INFINITY, f64::min);
    if !rmin.is_finite() || rmin <= tol || (a < TAU && 2. * rmin * (a / 2.).sin() <= tol) {
        return Err(unstable(
            "revolution approaches its axis or seam below tolerance",
        ));
    }
    if !strictly_monotone(profile, n, tol) && !strictly_monotone(profile, -n, tol) {
        // If height is constant or non-monotone, strictly monotone radius
        // still separates every orbit. Bound r(u) and the derivative control
        // vectors of the projected polynomial spline; each r·r' then has
        // constant sign over the entire parameter range.
        let radials: Vec<[f64; 3]> = profile
            .control_points
            .iter()
            .map(|c| {
                let v = perp(c.pos);
                [v.x, v.y, v.z]
            })
            .collect();
        let mut lo = radials[0];
        let mut hi = lo;
        let mut max_r: f64 = 0.;
        for &r in &radials {
            max_r = max_r.max(r[0].hypot(r[1]).hypot(r[2]));
            for k in 0..3 {
                lo[k] = lo[k].min(r[k]);
                hi[k] = hi[k].max(r[k]);
            }
        }
        let (mut increasing, mut decreasing) = (true, true);
        for r in radials.windows(2) {
            let (mut lb, mut ub) = (0., 0.);
            for k in 0..3 {
                let d = r[1][k] - r[0][k];
                let a = d * lo[k];
                let b = d * hi[k];
                lb += a.min(b);
                ub += a.max(b);
            }
            increasing &= lb.is_finite() && lb > tol * max_r;
            decreasing &= ub.is_finite() && ub < -tol * max_r;
        }
        if !increasing && !decreasing {
            return Err(unsupported(
                OP,
                "neither radius nor height has a strict monotonicity certificate",
            ));
        }
    }
    Ok(())
}
/// Curves remain in their native representation when supplied as a rail.
pub enum SweepRail<'a> {
    Nurbs(&'a crate::NurbsCurve),
    Analytic(&'a Curve3D),
}
impl<'a> From<&'a crate::NurbsCurve> for SweepRail<'a> {
    fn from(v: &'a crate::NurbsCurve) -> Self {
        Self::Nurbs(v)
    }
}
impl<'a> From<&'a Curve3D> for SweepRail<'a> {
    fn from(v: &'a Curve3D) -> Self {
        Self::Analytic(v)
    }
}

/// Exact sweep along a straight span or circular arc. A straight span also
/// accepts closed profiles, producing an uncapped side wall. The profile is
/// positioned in body space at the start of the rail. A circular rotation's
/// angular velocity is perpendicular to the planar rail tangent everywhere:
/// it uses parallel transport, not interpolation between sampled frames.
pub fn create_sweep1<'a>(
    id: BodyId,
    rail: impl Into<SweepRail<'a>>,
    profile: &crate::NurbsCurve,
    tol: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "sweep1";
    tol_check(tol)?;
    let (a, b) = match rail.into() {
        SweepRail::Nurbs(c) => straight(c, tol, OP)?,
        SweepRail::Analytic(Curve3D::Line { start, end })
            if finite(*start) && finite(*end) && start.distance(*end) > tol =>
        {
            (*start, *end)
        }
        SweepRail::Analytic(Curve3D::Arc {
            frame,
            radius,
            angles,
        }) => {
            RigidPlacement::try_from(*frame)?;
            let span = angles.max - angles.min;
            if !radius.is_finite()
                || *radius <= tol
                || !angles.min.is_finite()
                || !span.is_finite()
                || span <= 0.
                || span > TAU
                || (span < TAU && !((*radius * 2. * (span / 2.).sin()) > tol))
            {
                return Err(unstable(
                    "circular rail collapsed, wrapped or has an invalid angular trim",
                ));
            }
            return create_revolve(id, profile, frame.origin, frame.normal, span, tol);
        }
        SweepRail::Analytic(Curve3D::Circle { frame, radius }) => {
            RigidPlacement::try_from(*frame)?;
            if !radius.is_finite() || *radius <= tol {
                return Err(unstable("degenerate circle rail"));
            }
            return create_revolve(id, profile, frame.origin, frame.normal, TAU, tol);
        }
        _ => {
            return Err(unsupported(
                OP,
                "unsupported rail type or degenerate analytic rail",
            ))
        }
    };
    let delta = b - a;
    if profile.closed {
        // Straight sweep of a closed profile is an uncapped wall with
        // shared rulings, including the seam, not a face with folded trims.
        return sweep_curve_wall(id, profile, delta, tol);
    }
    certified_spline(profile, tol, OP)?;
    let d = delta.normalize();
    let (p, q) = (profile.start_point(), profile.end_point());
    let chord_perp = (q - p) - d * (q - p).dot(d);
    if chord_perp.length() <= tol || !strictly_monotone(profile, chord_perp.normalize(), tol) {
        validate_pure_extrusion(profile, &profile.translate(delta), tol, OP)?;
    }
    let s = crate::NurbsSurface::extrude(profile, delta);
    let base = nurbs(profile.clone());
    let domain = SurfaceDomain {
        u: base.1,
        v: range(0., 1.),
    };
    patch(
        id,
        Surface3D::NurbsSurface { surface: s },
        domain,
        [p, q, q + delta, p + delta],
        [
            base,
            line(q, q + delta),
            nurbs(profile.translate(delta)),
            line(p, p + delta),
        ],
        tol,
    )
}

// For a bilinear patch the oriented projected Jacobian is affine in (u,v).
// Strict positivity at all four corners therefore holds on the whole square.
// Moreover S(p)-S(q)=J((p+q)/2)(p-q), so the same test proves injectivity.
fn bilinear(id: BodyId, [p, q, r, s]: [Vec3; 4], tol: f64) -> R<BrepBodyV2> {
    let du = [q - p, r - s];
    let dv = [s - p, r - q];
    let normal = (du[0] + du[1]).cross(dv[0] + dv[1]).normalize();
    for u in du {
        for v in dv {
            let jac = u.cross(v).dot(normal);
            if !jac.is_finite() || jac <= tol * (u.length() + v.length()) {
                return Err(unstable(
                    "bilinear section pairing folds, crosses or collapses",
                ));
            }
        }
    }
    // Compatible two-point, degree-one clamped sections guarantee a genuinely
    // bilinear, non-rational patch (legacy loft fallback paths cannot apply).
    let surf =
        crate::NurbsSurface::loft(&[crate::NurbsCurve::line(p, q), crate::NurbsCurve::line(s, r)]);
    patch(
        id,
        Surface3D::NurbsSurface { surface: surf },
        SurfaceDomain {
            u: range(0., 1.),
            v: range(0., 1.),
        },
        [p, q, r, s],
        [line(p, q), line(q, r), line(s, r), line(p, s)],
        tol,
    )
}

/// Interpolate compatible open clamped sections: ruled for two sections,
/// interpolating polynomial B-spline through three or more. No section is
/// resampled; folded or uncertifiable control nets are rejected.
pub fn create_loft(id: BodyId, sections: &[crate::NurbsCurve], tol: f64) -> R<BrepBodyV2> {
    loft_with_spacing(id, sections, tol, false)
}

/// Space compatible open sections by the mean length of corresponding
/// control-point chords. A translation uses its single displacement exactly.
/// Two sections use the existing ruled loft, independent of spacing.
pub fn create_loft_chord_length(
    id: BodyId,
    sections: &[crate::NurbsCurve],
    tol: f64,
) -> R<BrepBodyV2> {
    loft_with_spacing(id, sections, tol, true)
}

fn loft_with_spacing(
    id: BodyId,
    sections: &[crate::NurbsCurve],
    tol: f64,
    chord_length: bool,
) -> R<BrepBodyV2> {
    const OP: &str = "loft";
    tol_check(tol)?;
    match sections {
        [a, b] => ruled(id, a, b, tol, OP),
        [_, _, _, ..] => interpolating_loft(id, sections, tol, chord_length),
        _ => Err(invalid("loft requires at least two sections")),
    }
}

fn control_curve(
    degree: usize,
    knots: &[f64],
    points: Vec<crate::ControlPoint>,
) -> R<crate::NurbsCurve> {
    Ok(crate::NurbsCurve::new(
        degree,
        knots.to_vec(),
        points,
        false,
    )?)
}

// A square net can fold between otherwise innocent-looking section curves.
// Certify all consecutive control differences in both parameter directions:
// positive U progress in x, positive V progress in y, and disjoint cones
// (slope_u * slope_v < 1). Convex combinations preserve both cones.
// The full surface is then one-to-one: projected U- and V-displacements
// cannot cancel unless both were zero.
pub(super) fn validate_loft_net(s: &crate::NurbsSurface, t: f64) -> R<()> {
    validate_loft_cones(s, t, false)
}

pub(super) fn validate_rational_loft_net(s: &crate::NurbsSurface, t: f64) -> R<()> {
    // The existing affine-Y certificate also covers shapes whose control
    // differences need not fit the more general two-cone projection.
    if validate_affine_rational_loft(s, t).is_ok() {
        return Ok(());
    }
    validate_loft_cones(s, t, true)
}

fn validate_loft_cones(s: &crate::NurbsSurface, t: f64, rational: bool) -> R<()> {
    const OP: &str = "loft";
    tol_check(t)?;
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.num_u < 2
        || s.num_v < 2
        || s.degree_u == 0
        || s.degree_v == 0
        || s.control_points
            .iter()
            .any(|cp| (!rational && cp.weight != 1.) || !finite(cp.pos))
    {
        let reason = if rational {
            "requires a finite compatible tensor-product control net"
        } else {
            "requires a finite nonrational tensor-product control net"
        };
        return Err(unsupported(OP, reason));
    }
    let weight_condition = if rational {
        if s.degree_u != s.num_u - 1 {
            return Err(unsupported(OP, "requires a single rational Bézier section span"));
        }
        let (mut lo, mut hi) = (f64::INFINITY, 0f64);
        for column in s.control_points.chunks_exact(s.num_v) {
            let w = column[0].weight;
            if !w.is_finite() || w <= 0. || column.iter().any(|p| p.weight != w) {
                return Err(unsupported(OP, "requires common positive section weights"));
            }
            lo = lo.min(w);
            hi = hi.max(w);
        }
        // At each fixed V, adjacent U differences of the rational Bézier
        // control rows lie in the U cone. The derivative numerator is a
        // nonnegative sum of forward pairs (B_j/B_i increases for j>i).
        // At fixed U the denominator is constant in V, so the standard
        // B-spline derivative is a positive combination of V differences.
        hi / lo
    } else {
        1.
    };
    for (n, p, knots) in [
        (s.num_u, s.degree_u, &s.knots_u),
        (s.num_v, s.degree_v, &s.knots_v),
    ] {
        crate::basis::validate_knots(n, p, knots)?;
        let (a, b) = (knots[p], knots[n]);
        if !((b - a).is_finite())
            || knots[..=p].iter().any(|x| *x != a)
            || knots[n..].iter().any(|x| *x != b)
            || knots[p + 1..n].windows(p + 1).any(|w| w[0] == w[p])
            || knots
                .windows(2)
                .any(|k| k[1] > k[0] && k[1] - k[0] < 1e-100)
        {
            return Err(unsupported(
                OP,
                "natural patch needs continuous, clamped and finite parameter domains",
            ));
        }
    }
    let at = |i: usize, j: usize| s.control_points[i * s.num_v + j].pos;
    let a = at(0, 0);
    let b = at(s.num_u - 1, 0);
    let c = at(s.num_u - 1, s.num_v - 1);
    let d = at(0, s.num_v - 1);
    let x = ((b - a) + (c - d)).normalize();
    let advance = (d - a) + (c - b);
    let y = (advance - x * advance.dot(x)).normalize();
    let (mut ku, mut kv) = (0f64, 0f64);
    for i in 0..s.num_u {
        for j in 0..s.num_v {
            let p = at(i, j);
            if !finite(p) || !weight_condition.is_finite()
                || weight_condition * maxabs(p) * 128. * f64::EPSILON >= t
            {
                return Err(unstable("loft control net exceeds requested precision"));
            }
            if i + 1 < s.num_u {
                let du = at(i + 1, j) - p;
                let dx = du.dot(x);
                if !dx.is_finite() || dx <= t {
                    return Err(unsupported(OP, "non-monotone loft U net"));
                }
                ku = ku.max((du.dot(y).abs() + t) / dx);
            }
            if j + 1 < s.num_v {
                let dv = at(i, j + 1) - p;
                let dy = dv.dot(y);
                if !dy.is_finite() || dy <= t {
                    return Err(unsupported(OP, "non-monotone loft V net"));
                }
                kv = kv.max((dv.dot(x).abs() + t) / dy);
            }
        }
    }
    if !ku.is_finite() || !kv.is_finite() || ku * kv >= 1. {
        return Err(unsupported(OP, "overlapping loft tangent cones"));
    }
    Ok(())
}

fn chord_loft_stations(sections: &[crate::NurbsCurve], tol: f64) -> R<Vec<f64>> {
    let mut stations = vec![0.];
    let mut length = 0.;
    for pair in sections.windows(2) {
        let (a, b) = (&pair[0].control_points, &pair[1].control_points);
        let delta = b[0].pos - a[0].pos;
        let norm = |d: Vec3| d.x.hypot(d.y).hypot(d.z);
        let displacements = || a.iter().zip(b).map(|(l, r)| r.pos - l.pos);
        let chord = if displacements().all(|d| d.distance(delta) <= tol) {
            // Retain the exact station calculation for translated sections.
            norm(delta)
        } else {
            // Use the common control basis, not a centroid (which can stay
            // fixed under rotation), and don't resample either section.
            displacements().map(|d| norm(d) / a.len() as f64).sum()
        };
        let next = length + chord;
        if !next.is_finite() || next <= length {
            return Err(unsupported("loft", "chord-length stations must be distinct"));
        }
        length = next;
        stations.push(length);
    }
    for v in &mut stations {
        *v /= length;
    }
    if !stations.windows(2).all(|v| v[0] < v[1]) {
        return Err(unsupported("loft", "chord-length stations must be distinct"));
    }
    Ok(stations)
}

fn interpolating_loft(
    id: BodyId,
    sections: &[crate::NurbsCurve],
    tol: f64,
    chord_length: bool,
) -> R<BrepBodyV2> {
    const OP: &str = "loft";
    let first = &sections[0];
    for c in sections {
        compatible_sections(first, c, tol, OP)?;
    }
    let uniform = crate::NurbsSurface::uniform_loft_stations(sections.len());
    let stations = if chord_length {
        chord_loft_stations(sections, tol)?
    } else {
        uniform.clone()
    };
    if first.control_points.iter().any(|p| p.weight != 1.) {
        if stations == uniform {
            if let Ok(original) = weighted_interpolating_loft(id.clone(), sections, tol) {
                return Ok(original);
            }
        }
        return weighted_loft_at_stations(id, sections, &stations, tol);
    }
    if first.domain() != (0., 1.) {
        return Err(unsupported(
            OP,
            "multi-section certificate needs common normalized polynomial basis",
        ));
    }
    let mut surf = if chord_length {
        crate::NurbsSurface::loft_at_stations(sections, &stations)
            .ok_or_else(|| unsupported(OP, "chord-length interpolation solve failed"))?
    } else {
        crate::NurbsSurface::loft(sections)
    };
    if surf.degree_u != first.degree
        || surf.knots_u != first.knots
        || surf.num_u != first.control_points.len()
        || surf.num_v != sections.len()
        || surf
            .control_points
            .iter()
            .any(|cp| !cp.weight.is_finite() || (cp.weight - 1.).abs() > 128. * f64::EPSILON)
    {
        return Err(unsupported(
            OP,
            "interpolator did not retain the expected polynomial control net",
        ));
    }
    // All input weights are identically one. The interpolating weight
    // function is therefore identically one, independent of coordinate
    // solve rounding. Re-establish that exact identity before certification.
    for cp in &mut surf.control_points {
        cp.weight = 1.;
    }
    validate_loft_net(&surf, tol)?;
    let mut sides = Vec::new();
    for i in 0..surf.num_u {
        let column = control_curve(
            surf.degree_v,
            &surf.knots_v,
            surf.control_points[i * surf.num_v..(i + 1) * surf.num_v].to_vec(),
        )?;
        // Prove interpolation for the complete section, not selected test
        // points: same knots, degree and all U coefficients within tolerance.
        for (input, &v) in sections.iter().zip(&stations) {
            if !(column.evaluate(v).distance(input.control_points[i].pos) <= tol) {
                return Err(unsupported(
                    OP,
                    "interpolator missed an input section coefficient",
                ));
            }
        }
        if i == 0 || i + 1 == surf.num_u {
            sides.push(column)
        }
    }
    let left = &sides[0];
    let right = &sides[1];
    let bottom = control_curve(
        surf.degree_u,
        &surf.knots_u,
        (0..surf.num_u)
            .map(|i| surf.control_points[i * surf.num_v])
            .collect(),
    )?;
    let top = control_curve(
        surf.degree_u,
        &surf.knots_u,
        (0..surf.num_u)
            .map(|i| surf.control_points[(i + 1) * surf.num_v - 1])
            .collect(),
    )?;
    let quad = [
        bottom.start_point(),
        bottom.end_point(),
        top.end_point(),
        top.start_point(),
    ];
    let edges = [
        nurbs(bottom),
        nurbs(right.clone()),
        nurbs(top),
        nurbs(left.clone()),
    ];
    patch(
        id,
        Surface3D::NurbsSurface { surface: surf },
        SurfaceDomain {
            u: range(0., 1.),
            v: range(0., 1.),
        },
        quad,
        edges,
        tol,
    )
}
fn exact_mid(a: f64, b: f64) -> Option<f64> {
    if a * 0.5 * 2. != a || b * 0.5 * 2. != b {
        return None;
    }
    exact_add(a * 0.5, b * 0.5)
}

fn exact_add(a: f64, b: f64) -> Option<f64> {
    // TwoSum preserves the residual of the real addition, including
    // cancellation; reject an unrepresentable control rather than fit it.
    let s = a + b;
    let bv = s - a;
    let residual = (a - (s - bv)) + (b - bv);
    (s.is_finite() && residual == 0.).then_some(s)
}

const LOFT_QUADRATIC: [f64; 6] = [0., 0., 0., 1., 1., 1.];

pub(super) fn validate_three_station_rational_loft(s: &crate::NurbsSurface, t: f64) -> R<()> {
    if (s.degree_u, s.num_u, s.degree_v, s.num_v) != (2, 3, 2, 3) {
        return Err(unsupported("loft", "requires a biquadratic rational patch"));
    }
    validate_rational_loft_net(s, t)
}

fn validate_affine_rational_loft(s: &crate::NurbsSurface, t: f64) -> R<()> {
    const OP: &str = "loft";
    tol_check(t)?;
    let fail = || unsupported(OP, "requires a regular 3-station rational graph");
    if (
        s.degree_u,
        s.num_u,
        s.degree_v,
        s.num_v,
        s.control_points.len(),
    ) != (2, 3, 2, 3, 9)
        || s.knots_u.as_slice() != LOFT_QUADRATIC
        || s.knots_v.as_slice() != LOFT_QUADRATIC
    {
        return Err(fail());
    }
    let mut station = [0.; 3];
    for (j, y) in station.iter_mut().enumerate() {
        *y = s.control_points[j].pos.y;
    }
    if exact_mid(station[0], station[2]) != Some(station[1])
        || station.windows(2).any(|a| a[1] - a[0] <= t)
    {
        return Err(fail());
    }
    let cp = |i: usize, j: usize| s.control_points[i * 3 + j];
    for i in 0..3 {
        let w = cp(i, 0).weight;
        if !(0.5..=1.5).contains(&w) {
            return Err(fail());
        }
        for (j, y) in station.into_iter().enumerate() {
            let p = cp(i, j);
            if p.weight != w
                || p.pos.y != y
                || !finite(p.pos)
                || maxabs(p.pos) * 128. * f64::EPSILON >= t
                || (i < 2 && cp(i + 1, j).pos.x - p.pos.x <= t)
            {
                return Err(fail());
            }
        }
    }
    // Weights depend only on U. Y is the same affine V function across
    // the width, and the positive rational U derivative is a combination
    // of strictly forward control differences for each fixed V.
    // Therefore Y selects one V and X selects one U on the entire patch.
    Ok(())
}

fn weighted_interpolating_loft(
    id: BodyId,
    sections: &[crate::NurbsCurve],
    t: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "loft";
    let fail = || {
        unsupported(
            OP,
            "weighted loft needs three exactly representable quadratic stations",
        )
    };
    let [a, m, z] = sections else {
        return Err(fail());
    };
    if a.degree != 2 || a.control_points.len() != 3 || a.knots.as_slice() != LOFT_QUADRATIC {
        return Err(fail());
    }
    let mid_component = |a: f64, m: f64, z: f64| {
        exact_mid(a, z)
            .and_then(|h| exact_add(2. * m, -h))
            .ok_or_else(fail)
    };
    let mut net = Vec::with_capacity(9);
    for i in 0..3 {
        let [l, c, r] = [a, m, z].map(|s| s.control_points[i]);
        let p = Vec3::new(
            mid_component(l.pos.x, c.pos.x, r.pos.x)?,
            mid_component(l.pos.y, c.pos.y, r.pos.y)?,
            mid_component(l.pos.z, c.pos.z, r.pos.z)?,
        );
        net.extend([l, crate::ControlPoint::new(p, l.weight), r]);
    }
    let surface =
        crate::NurbsSurface::new(2, 2, a.knots.clone(), LOFT_QUADRATIC.to_vec(), 3, 3, net)?;
    validate_affine_rational_loft(&surface, t)?;
    let left = crate::brep::surface_v_curve(&surface, 0);
    let right = crate::brep::surface_v_curve(&surface, 2);
    let bounds = [
        a.start_point(),
        a.end_point(),
        z.end_point(),
        z.start_point(),
    ];
    patch(
        id,
        Surface3D::NurbsSurface { surface },
        SurfaceDomain {
            u: range(0., 1.),
            v: range(0., 1.),
        },
        bounds,
        [
            nurbs(a.clone()),
            nurbs(right),
            nurbs(z.clone()),
            nurbs(left),
        ],
        t,
    )
}

fn weighted_loft_at_stations(
    id: BodyId,
    sections: &[crate::NurbsCurve],
    stations: &[f64],
    tol: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "loft";
    let first = &sections[0];
    let last = &sections[sections.len() - 1];
    // Common U weights factor out of each V collocation column. Solve
    // ordinary control positions in V, then attach the exact authored w_i.
    // This also avoids dividing the solve's tolerance by a weight scale.
    let mut positions = sections.to_vec();
    for curve in &mut positions {
        for cp in &mut curve.control_points {
            cp.weight = 1.;
        }
    }
    let mut surface = crate::NurbsSurface::loft_at_stations(&positions, stations)
        .ok_or_else(|| unsupported(OP, "rational loft interpolation solve failed"))?;
    for (i, row) in surface.control_points.chunks_exact_mut(surface.num_v).enumerate() {
        row[0].pos = first.control_points[i].pos;
        row[surface.num_v - 1].pos = last.control_points[i].pos;
        let column = control_curve(
            surface.degree_v,
            &surface.knots_v,
            row.iter().map(|p| crate::ControlPoint::new(p.pos, 1.)).collect(),
        )?;
        // An error bound on every U coefficient bounds the whole section
        // because its normalized positive rational basis is a partition of unity.
        for (section, &v) in sections.iter().zip(stations) {
            if !(column.evaluate(v).distance(section.control_points[i].pos) <= tol) {
                return Err(unsupported(OP, "interpolator missed a rational section coefficient"));
            }
        }
        for p in row {
            p.weight = first.control_points[i].weight;
        }
    }
    validate_rational_loft_net(&surface, tol)?;
    let left = crate::brep::surface_v_curve(&surface, 0);
    let right = crate::brep::surface_v_curve(&surface, surface.num_u - 1);
    let (u0, u1) = first.domain();
    patch(
        id,
        Surface3D::NurbsSurface { surface },
        SurfaceDomain { u: range(u0, u1), v: range(0., 1.) },
        [first.start_point(), first.end_point(), last.end_point(), last.start_point()],
        [nurbs(first.clone()), nurbs(right), nurbs(last.clone()), nurbs(left)],
        tol,
    )
}

fn compatible_sections(
    a: &crate::NurbsCurve,
    b: &crate::NurbsCurve,
    t: f64,
    op: &'static str,
) -> R<()> {
    certified_spline(a, t, op)?;
    certified_spline(b, t, op)?;
    if a.degree != b.degree
        || a.knots != b.knots
        || a.control_points
            .iter()
            .zip(&b.control_points)
            .any(|(l, h)| l.weight != h.weight)
    {
        return Err(unsupported(
            op,
            "incompatible section degree, knot parametrization or corresponding weights",
        ));
    }
    Ok(())
}
fn seg_dist_2d(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    let cross = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let o1 = cross(a, b, c);
    let o2 = cross(a, b, d);
    let o3 = cross(c, d, a);
    let o4 = cross(c, d, b);
    if (o1 > 0. && o2 < 0. || o1 < 0. && o2 > 0.) && (o3 > 0. && o4 < 0. || o3 < 0. && o4 > 0.) {
        return 0.;
    }
    let pt_seg = |p: [f64; 2], s0: [f64; 2], s1: [f64; 2]| {
        let vx = s1[0] - s0[0];
        let vy = s1[1] - s0[1];
        let len_sq = vx * vx + vy * vy;
        let t = if len_sq > 0. {
            (((p[0] - s0[0]) * vx + (p[1] - s0[1]) * vy) / len_sq).clamp(0., 1.)
        } else {
            0.
        };
        let dx = p[0] - (s0[0] + t * vx);
        let dy = p[1] - (s0[1] + t * vy);
        (dx * dx + dy * dy).sqrt()
    };
    pt_seg(a, c, d)
        .min(pt_seg(b, c, d))
        .min(pt_seg(c, a, b))
        .min(pt_seg(d, a, b))
}

/// Validates a pure-translation extrusion of a simple open curve (including
/// non-monotone S/C/U/wavy NURBS curves and L/U/zigzag polylines) by checking
/// constant displacement, non-degenerate transverse projection, no 180-degree
/// fold-back, and no self-intersection in the plane perpendicular to `delta`.
fn validate_pure_extrusion(
    a: &crate::NurbsCurve,
    b: &crate::NurbsCurve,
    t: f64,
    op: &'static str,
) -> R<()> {
    compatible_sections(a, b, t, op)?;
    if a.control_points.len() < 2 {
        return Err(unsupported(op, "profile needs at least two control points"));
    }
    let delta = b.control_points[0].pos - a.control_points[0].pos;
    if !finite(delta) || delta.length() <= t {
        return Err(unsupported(op, "extrusion displacement is degenerate"));
    }
    for (lo, hi) in a.control_points.iter().zip(&b.control_points) {
        if ((hi.pos - lo.pos) - delta).length() > t {
            return Err(unsupported(op, "sections are not a pure translation"));
        }
    }
    let d = delta.normalize();
    let seed = if d.z.abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let e1 = seed.cross(d).normalize();
    let e2 = d.cross(e1).normalize();
    let proj = |p: Vec3| [p.dot(e1), p.dot(e2)];

    let (u0, u1) = a.domain();
    let mut knots: Vec<f64> = Vec::new();
    for &k in &a.knots {
        if k >= u0 && k <= u1 && knots.last().is_none_or(|&prev| k > prev + 1e-12) {
            knots.push(k);
        }
    }
    if knots.len() < 2 {
        return Err(unsupported(op, "profile has no active knot span"));
    }
    let spans = knots.len() - 1;
    let max_sub = if a.degree == 1 {
        1_usize
    } else {
        (512 / spans).clamp(1, 16)
    };
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(spans * max_sub + 1);
    for (si, w) in knots.windows(2).enumerate() {
        let (k0, k1) = (w[0], w[1]);
        let start = if si == 0 { 0 } else { 1 };
        for step in start..=max_sub {
            let u = k0 + (k1 - k0) * (step as f64 / max_sub as f64);
            let p = a.evaluate(u);
            if !finite(p) {
                return Err(unsupported(op, "nonfinite profile point"));
            }
            pts.push(proj(p));
        }
    }
    if pts.len() < 2 {
        return Err(unsupported(op, "profile has insufficient transverse points"));
    }
    let segs: Vec<[f64; 2]> = pts
        .windows(2)
        .map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]])
        .collect();
    let lens: Vec<f64> = segs.iter().map(|s| (s[0] * s[0] + s[1] * s[1]).sqrt()).collect();
    if lens.iter().any(|&l| !l.is_finite() || l <= t) {
        return Err(unsupported(
            op,
            "profile segment is parallel to or collapsed along extrusion axis",
        ));
    }
    for i in 0..segs.len().saturating_sub(1) {
        let (s1, s2) = (segs[i], segs[i + 1]);
        let dot = s1[0] * s2[0] + s1[1] * s2[1];
        let cross = s1[0] * s2[1] - s1[1] * s2[0];
        if dot < 0. && cross.abs() <= t * lens[i] * lens[i + 1] {
            return Err(unsupported(op, "profile folds back on itself"));
        }
    }
    for i in 0..segs.len() {
        for j in (i + 2)..segs.len() {
            if seg_dist_2d(pts[i], pts[i + 1], pts[j], pts[j + 1]) <= t {
                return Err(unsupported(op, "profile self-intersects in transverse plane"));
            }
        }
    }
    Ok(())
}

/// Sufficient certificate for a persisted (p,1) ruled surface; callers must
/// separately prove that its actual surface coefficients and trims match.
pub(super) fn validate_ruled_sections(
    a: &crate::NurbsCurve,
    b: &crate::NurbsCurve,
    t: f64,
) -> Result<(), BrepV2Error> {
    let op = "ruled control net";
    compatible_sections(a, b, t, op)?;
    if sweep2_quarter_annulus::certifies(a, b) {
        return Ok(());
    }
    let mono_check = (|| -> Result<(), BrepV2Error> {
        let (p, q, s, r) = (
            a.start_point(),
            a.end_point(),
            b.start_point(),
            b.end_point(),
        );
        let x_raw = (q - p) + (r - s);
        if x_raw.length() <= t {
            return Err(unsupported(op, "cannot prove section monotonicity"));
        }
        let x = x_raw.normalize();
        let normal_advance = (s - p) + (r - q);
        let y_raw = normal_advance - x * normal_advance.dot(x);
        if y_raw.length() <= t {
            return Err(unsupported(op, "cannot certify a nonfolding ruled control net"));
        }
        let y = y_raw.normalize();
        // For any fixed v, u-derivatives are positive combinations of adjacent
        // B-spline control differences interpolated between the two sections.
        // Hence ΔX>0 and |ΔY|<=k ΔX for *every* section interval. For any fixed
        // u, increasing v gives ΔY>m Δv and |ΔX|<=M Δv from the ruling control
        // vectors. k M < m makes these displacement cones disjoint; no two UV
        // points can coincide. This is a sufficient global injectivity proof,
        // not a finite grid of sampled Jacobians.
        let mut k: f64 = 0.;
        for c in [a, b] {
            for cp in c.control_points.windows(2) {
                let d = cp[1].pos - cp[0].pos;
                let dx = d.dot(x);
                if !dx.is_finite() || dx <= t {
                    return Err(unsupported(op, "cannot prove section monotonicity"));
                }
                k = k.max(d.dot(y).abs() / dx);
            }
        }
        let (mut m, mut big_m) = (f64::INFINITY, 0f64);
        for (lo, hi) in a.control_points.iter().zip(&b.control_points) {
            let d = hi.pos - lo.pos;
            m = m.min(d.dot(y));
            big_m = big_m.max(d.dot(x).abs());
        }
        if !m.is_finite() || !k.is_finite() || !big_m.is_finite() || m <= k * big_m + t {
            return Err(unsupported(
                op,
                "cannot certify a nonfolding ruled control net",
            ));
        }
        Ok(())
    })();
    match mono_check {
        Ok(()) => Ok(()),
        Err(orig_err) => validate_pure_extrusion(a, b, t, op).map_err(|pure_err| {
            if matches!(pure_err, BrepV2Error::UnsupportedGeometry { .. }) {
                pure_err
            } else {
                orig_err
            }
        }),
    }
}

#[path = "sweep2_quarter_annulus.rs"]
mod sweep2_quarter_annulus;

#[path = "sweep2_align_rails.rs"]
mod sweep2_align_rails;
fn ruled(
    id: BodyId,
    a: &crate::NurbsCurve,
    b: &crate::NurbsCurve,
    t: f64,
    op: &'static str,
) -> R<BrepBodyV2> {
    compatible_sections(a, b, t, op)?;
    let (p, q, s, r) = (
        a.start_point(),
        a.end_point(),
        b.start_point(),
        b.end_point(),
    );
    if a.degree == 1
        && a.control_points.len() == 2
        && a.control_points[0].weight == a.control_points[1].weight
        && a.domain() == (0., 1.)
    {
        return bilinear(id, [p, q, r, s], t);
    }
    validate_ruled_sections(a, b, t)?;
    let net = a
        .control_points
        .iter()
        .zip(&b.control_points)
        .flat_map(|(&lo, &hi)| [lo, hi])
        .collect();
    let surface = crate::NurbsSurface::new(
        a.degree,
        1,
        a.knots.clone(),
        vec![0., 0., 1., 1.],
        a.control_points.len(),
        2,
        net,
    )?;
    let base = nurbs(a.clone());
    let domain = SurfaceDomain {
        u: base.1,
        v: range(0., 1.),
    };
    patch(
        id,
        Surface3D::NurbsSurface { surface },
        domain,
        [p, q, r, s],
        [base, line(q, r), nurbs(b.clone()), line(p, s)],
        t,
    )
}
/// One section joins two oriented rails. Straight rails permit an open
/// clamped section, with chord-affine displacement. A straight section
/// between compatible curved rails gives their exact equal-parameter ruling.
/// The skin must pass the global nonfolding certificate in both cases.
pub fn create_sweep2(
    id: BodyId,
    rail1: &crate::NurbsCurve,
    rail2: &crate::NurbsCurve,
    section: &crate::NurbsCurve,
    tol: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "sweep2";
    certified_spline(rail1, tol, OP)?;
    certified_spline(rail2, tol, OP)?;
    certified_spline(section, tol, OP)?;
    let (p, s) = (rail1.start_point(), rail1.end_point());
    let (q, r) = (rail2.start_point(), rail2.end_point());
    // No endpoint snapping: the requested rail and section delimit the same
    // boundary, rather than a different one chosen within a UI tolerance.
    if p != section.start_point() || q != section.end_point() {
        return Err(invalid(
            "section must meet the rail starts exactly in rail order",
        ));
    }
    if rail1.degree != 1
        || rail1.control_points.len() != 2
        || rail2.degree != 1
        || rail2.control_points.len() != 2
    {
        straight(section, tol, OP)?;
        let aligned;
        let (rail1, rail2) = if rail1.degree != rail2.degree || rail1.knots != rail2.knots {
            aligned = sweep2_align_rails::align(rail1, rail2).ok_or_else(|| {
                unsupported(OP, "cannot represent an exact common basis for the two rails")
            })?;
            (&aligned.0, &aligned.1)
        } else {
            (rail1, rail2)
        };
        validate_ruled_sections(rail1, rail2, tol)?;
        let n = rail1.control_points.len();
        let degree = rail1.degree;
        let net = rail1
            .control_points
            .iter()
            .chain(&rail2.control_points)
            .copied()
            .collect();
        let surface = crate::NurbsSurface::new(
            1,
            degree,
            vec![0., 0., 1., 1.],
            rail1.knots.clone(),
            2,
            n,
            net,
        )?;
        let left = nurbs(rail1.clone());
        let domain = SurfaceDomain {
            u: range(0., 1.),
            v: left.1,
        };
        return patch(
            id,
            Surface3D::NurbsSurface { surface },
            domain,
            [p, q, r, s],
            [line(p, q), nurbs(rail2.clone()), line(s, r), left],
            tol,
        );
    }
    if p.distance(s) <= tol || q.distance(r) <= tol {
        return Err(unstable("collapsed straight rail"));
    }
    let width = p.distance(q);
    if !width.is_finite() || width <= tol {
        return Err(unstable("rail starts coincide"));
    }
    let axis = (q - p).normalize();
    let first = s - p;
    let last = r - q;
    let mut top = section.clone();
    for cp in &mut top.control_points {
        let f = (cp.pos - p).dot(axis) / width;
        cp.pos = cp.pos + first.lerp(last, f);
    }
    top.control_points[0].pos = s;
    if let Some(end) = top.control_points.last_mut() {
        end.pos = r;
    }
    ruled(id, section, &top, tol, OP)
}

/// Preserve the existing local arithmetic budget, then certify the finite
/// authored polynomial control net and floor corners under an exact signed
/// permutation and translation. This proves the affine image of the whole
/// mathematical graph, NOT the binary64 precision of all evaluated world
/// points; world-coordinate consumers retain their own precision checks.
fn exact_heightfield_placement(
    placement: RigidPlacement,
    roof: &crate::NurbsSurface,
    tol: f64,
) -> bool {
    let p = placement.frame();
    let signed = |v: Vec3| {
        let c = [v.x, v.y, v.z];
        c.iter().filter(|&&x| x == 0.).count() == 2
            && c.iter().any(|x| x.abs() == 1.)
    };
    if ![p.x_axis, p.y_axis, p.normal].into_iter().all(signed) {
        return false;
    }
    let exact = |point: Vec3| {
        if !finite(point) || maxabs(point) * 128. * f64::EPSILON >= tol {
            return false;
        }
        // Signed coordinate permutation is exact; only the translation
        // addition may lose bits. Check its error-free residual.
        placement
            .world_vector(point)
            .ok()
            .and_then(|v| super::transform::exact_vector_sum(p.origin, v))
            .is_some()
    };
    roof.control_points.iter().all(|c| {
        c.weight == 1. && exact(c.pos) && exact(Vec3::new(c.pos.x, c.pos.y, 0.))
    })
}

/// Closed solid between a flat rectangular floor and an exact tensor-product
/// NURBS roof with four straight (possibly sloping) eaves. The supplied roof is **body-local**:
/// x=width*u, y=depth*v, floor z=0 and normalized knot domains. The caller's
/// frame is retained as rigid placement, never baked into the control net.
/// Boundary controls reproduce the four eave lines exactly and all control
/// heights stay strictly above the floor. The bounded rational alternative
/// has one weighted center, unit-weight straight level eaves, and a
/// certified non-affine rectangular projection. Other rational nets and
/// curved eaves are explicitly refused.
pub fn create_heightfield_solid(
    id: BodyId,
    frame: Plane,
    width: f64,
    depth: f64,
    roof: &crate::NurbsSurface,
    tol: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "rectangular heightfield solid";
    tol_check(tol)?;
    let placement = RigidPlacement::try_from(frame)?;
    if !width.is_finite() || !depth.is_finite() || width <= tol || depth <= tol {
        return Err(invalid("roof width and depth must exceed tolerance"));
    }
    let nu = roof.num_u;
    let nv = roof.num_v;
    if nu.checked_mul(nv) != Some(roof.control_points.len())
        || nu < 2
        || nv < 2
        || roof.degree_u == 0
        || roof.degree_v == 0
    {
        return Err(invalid("invalid tensor roof control dimensions"));
    }
    for (n, p, k) in [
        (nu, roof.degree_u, &roof.knots_u),
        (nv, roof.degree_v, &roof.knots_v),
    ] {
        crate::basis::validate_knots(n, p, k)?;
        if k[..=p].iter().any(|a| *a != 0.)
            || k[n..].iter().any(|a| *a != 1.)
            || k[p + 1..n].windows(p + 1).any(|w| w[0] == w[p])
            || k.windows(2).any(|w| w[1] > w[0] && w[1] - w[0] < 1e-100)
        {
            return Err(unsupported(
                OP,
                "requires clamped normalized continuous knot domains",
            ));
        }
    }
    let rational_eave = if roof.control_points.iter().any(|cp| cp.weight != 1.) {
        Some(super::roof_graph::bounded_rational_roof(roof, width, depth, tol)
            .ok_or_else(|| unsupported(OP, "rational roof must have one bounded weighted center and straight level unit-weight eaves"))?.0)
    } else {
        None
    };
    let heights = rational_eave.map_or_else(
        || {
            [
                roof.control_points[0].pos.z,
                roof.control_points[(nu - 1) * nv].pos.z,
                roof.control_points[nu * nv - 1].pos.z,
                roof.control_points[nv - 1].pos.z,
            ]
        },
        |z| [z; 4],
    );
    // B-splines reproduce a linear coordinate when its controls are the
    // Greville abscissae. Nonnegative basis functions sum to one, therefore
    // projection is the rectangle everywhere and z remains strictly above
    // its minimum control height minus roundoff. Thus roof and floor cannot
    // cross, and only the four perimeter curves can meet the walls
    // on the complete continuum, without a tessellated proxy.
    let greville =
        |k: &[f64], p: usize, i: usize| k[i + 1..=i + p].iter().sum::<f64>() / (p as f64);
    for i in 0..nu {
        for j in 0..nv {
            let cp = roof.control_points[i * nv + j];
            if rational_eave.is_some() {
                if maxabs(placement.world_point(cp.pos)?) * 128. * f64::EPSILON >= tol {
                    return Err(unstable("roof placement exceeds requested precision"));
                }
                continue;
            }

            let z = cp.pos.z;
            if !finite(cp.pos) || cp.weight != 1. {
                return Err(unsupported(
                    OP,
                    "requires finite unit-weight polynomial controls",
                ));
            }
            if cp.pos.x != width * greville(&roof.knots_u, roof.degree_u, i)
                || cp.pos.y != depth * greville(&roof.knots_v, roof.degree_v, j)
            {
                return Err(unsupported(
                    OP,
                    "control net does not reproduce the rectangular XY graph",
                ));
            }
            if z <= tol {
                return Err(unsupported(
                    OP,
                    "control height does not separate the roof from the floor",
                ));
            }
            let u = greville(&roof.knots_u, roof.degree_u, i);
            let v = greville(&roof.knots_v, roof.degree_v, j);
            let interp = |a: f64, b: f64, f: f64| {
                if f == 1. {
                    b
                } else if f == 0. || a == b {
                    a
                } else {
                    a * (1. - f) + b * f
                }
            };
            let boundary = if j == 0 {
                Some(interp(heights[0], heights[1], u))
            } else if j + 1 == nv {
                Some(interp(heights[3], heights[2], u))
            } else if i == 0 {
                Some(interp(heights[0], heights[3], v))
            } else if i + 1 == nu {
                Some(interp(heights[1], heights[2], v))
            } else {
                None
            };
            if boundary.is_some_and(|expected| z != expected) {
                return Err(unsupported(
                    OP,
                    "eave control points must reproduce straight lines",
                ));
            }
        }
    }
    if rational_eave.is_none()
        && !roof.control_points.iter().all(|cp| {
            placement
                .world_point(cp.pos)
                .is_ok_and(|p| maxabs(p) * 128. * f64::EPSILON < tol)
        })
        && !exact_heightfield_placement(placement, roof, tol)
    {
        return Err(unstable("roof placement exceeds requested precision"));
    }
    let xy = [[0., 0.], [width, 0.], [width, depth], [0., depth]];
    let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    let floor = xy.map(|p| Vec3::new(p[0], p[1], 0.));
    let summit = std::array::from_fn::<_, 4, _>(|i| floor[i] + Vec3::unit_z() * heights[i]);
    let mut b = Builder::new(id, true)?;
    b.body.placement = placement;
    let mut bottom = Vec::new();
    let mut top = Vec::new();
    for i in 0..4 {
        let j = (i + 1) % 4;
        let vi = vertex_id(0, i, 0);
        let ti = vertex_id(0, i, 1);
        b.body.vertices.extend([
            Vertex {
                id: vi.clone(),
                position: floor[i],
            },
            Vertex {
                id: ti.clone(),
                position: summit[i],
            },
        ]);
        let bot = edge_id(0, i, "base");
        let cap = edge_id(0, i, "top");
        let side = edge_id(0, i, "rail");
        for (id, start, end, (curve, domain)) in [
            (
                bot.clone(),
                vi.clone(),
                vertex_id(0, j, 0),
                line(floor[i], floor[j]),
            ),
            (
                cap.clone(),
                ti.clone(),
                vertex_id(0, j, 1),
                line(summit[i], summit[j]),
            ),
            (side, vi, ti, line(floor[i], summit[i])),
        ] {
            b.body.edges.push(Edge {
                id,
                start,
                end,
                curve,
                domain,
            });
        }
        bottom.push((bot, false, uvline(xy[j], xy[i], true)));
        top.push((cap, true, uvline(uv[i], uv[j], true)));
    }
    bottom.reverse();
    b.face(
        face_id("base"),
        Surface3D::Plane { frame: Plane::xy() },
        SurfaceDomain {
            u: range(0., width),
            v: range(0., depth),
        },
        false,
        vec![bottom],
    );
    b.face(
        face_id("top"),
        Surface3D::NurbsSurface {
            surface: roof.clone(),
        },
        SurfaceDomain {
            u: range(0., 1.),
            v: range(0., 1.),
        },
        true,
        vec![top],
    );
    for i in 0..4 {
        let j = (i + 1) % 4;
        let x = (floor[j] - floor[i]).normalize();
        let plane = Plane {
            origin: floor[i],
            x_axis: x,
            y_axis: Vec3::unit_z(),
            normal: x.cross(Vec3::unit_z()),
        };
        let span = if i % 2 == 0 { width } else { depth };
        let coords = [[0., 0.], [span, 0.], [span, heights[j]], [0., heights[i]]];
        let ids = [
            (edge_id(0, i, "base"), true),
            (edge_id(0, j, "rail"), true),
            (edge_id(0, i, "top"), false),
            (edge_id(0, i, "rail"), false),
        ];
        let edges = ids
            .into_iter()
            .enumerate()
            .map(|(k, (id, f))| (id, f, uvline(coords[k], coords[(k + 1) % 4], true)))
            .collect();
        b.face(
            FaceId(format!("side:0:{i}")),
            Surface3D::Plane { frame: plane },
            SurfaceDomain {
                u: range(0., span),
                v: range(0., heights[i].max(heights[j])),
            },
            true,
            vec![edges],
        );
    }
    b.finish(true)
}

#[path = "ruled_strip.rs"]
mod ruled_strip;
pub use ruled_strip::create_ruled_strip;

#[path = "stepped_prism.rs"]
mod stepped_prism;
pub use stepped_prism::{
    create_stepped_prism, create_stepped_prism_with_blind_well, create_stepped_prism_with_shafts,
    BlindWell,
};

#[cfg(test)]
#[path = "exact_line_to_arc_join_tests.rs"]
mod exact_line_to_arc_join_tests;
