//! Owned trim transfer for the strict convex planar SSI slice.
//! A fragment is a certified directed boundary, not a replacement body and
//! not a set of sampled points. Fragments can be clipped repeatedly. This
//! module does not classify volumes or invent stitch topology.
use super::super::*;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];
const OP: &str = "boolean.trim_split";

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn unresolved(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}
fn qualified(body: &BodyId, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: body.clone(),
        entity,
    }
}
fn check_tolerance(t: f64) -> R<()> {
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected a finite positive length".into(),
        });
    }
    Ok(())
}
fn good_range(a: f64, z: f64) -> bool {
    a.is_finite() && z.is_finite() && a < z && (z - a).is_finite()
}

/// An interval measured on the original master, in actual traversal order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectedInterval {
    pub start: f64,
    pub end: f64,
}
impl DirectedInterval {
    pub fn increasing(self) -> ParameterRange {
        ParameterRange {
            min: self.start.min(self.end),
            max: self.start.max(self.end),
        }
    }
    pub fn orientation(self) -> Orientation {
        if self.start < self.end {
            Orientation::Forward
        } else {
            Orientation::Reversed
        }
    }
    fn reverse(self) -> Self {
        Self {
            start: self.end,
            end: self.start,
        }
    }
}

/// Lexical identity of a raw SSI branch. Both chart adapters must carry
/// the same two support refs in the same order and the same ordinal;
/// the master is kept in that branch's raw parameterization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionKey {
    pub first: TopologyRef,
    pub second: TopologyRef,
    pub branch: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RailKey {
    Authored(TopologyRef),
    Section(SectionKey),
}

/// The original finite-line basis or a raw, unbounded SSI line basis.
/// 'Affine' is not converted to [0,1]; its section interval carries SSI t.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineMaster {
    Interpolate { start: Vec3, end: Vec3 },
    Affine { origin: Vec3, direction: Vec3 },
}
impl LineMaster {
    fn endpoints(self) -> (Vec3, Vec3, bool) {
        match self {
            Self::Interpolate { start, end } => (start, end, true),
            Self::Affine { origin, direction } => (origin, direction, false),
        }
    }
    fn exact_at(self, t: f64, p: Vec3) -> bool {
        let (a, d, lerp) = self.endpoints();
        bounded3(a)
            && bounded3(d)
            && bounded3(p)
            && bounded(t)
            && xyz(p)
                .into_iter()
                .zip(xyz(a))
                .zip(xyz(d))
                .all(|((p, a), d)| affine_eq(p, a, d, t, lerp))
    }
    fn point(self, t: f64) -> Vec3 {
        let (a, d, lerp) = self.endpoints();
        let d = if lerp { d - a } else { d };
        Vec3::new(
            d.x.mul_add(t, a.x),
            d.y.mul_add(t, a.y),
            d.z.mul_add(t, a.z),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum VertexOrigin {
    Authored(TopologyRef),
    OnRail { rail: RailKey, parameter: f64 },
}
#[derive(Debug, Clone, PartialEq)]
pub struct TrimVertex {
    pub point: Vec3,
    pub origin: VertexOrigin,
}
#[derive(Debug, Clone, PartialEq)]
pub struct TrimUse {
    pub rail: RailKey,
    pub authored_use: Option<TopologyRef>,
    pub master: LineMaster,
    pub interval: DirectedInterval,
    pub pcurve: PCurve2D,
    pub start: TrimVertex,
    pub end: TrimVertex,
}
impl TrimUse {
    fn uv(&self) -> (Uv, Uv, ParameterRange) {
        let PCurve2D::Line { start, end, domain } = self.pcurve else {
            unreachable!("sealed line-use receipt")
        };
        (start, end, domain)
    }
    fn reverse(mut self) -> Self {
        std::mem::swap(&mut self.start, &mut self.end);
        self.interval = self.interval.reverse();
        let PCurve2D::Line { start, end, .. } = &mut self.pcurve else {
            unreachable!("sealed line-use receipt")
        };
        std::mem::swap(start, end);
        self
    }
}

/// Private construction preserves the original face chart and an exact
/// strict convex directed cycle. Read access is available to the stitcher.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvexPlanarFragment {
    owner: TopologyRef,
    source_loop: LoopId,
    placement: RigidPlacement,
    frame: Plane,
    orientation: Orientation,
    source_domain: SurfaceDomain,
    uses: Vec<TrimUse>,
}
impl ConvexPlanarFragment {
    pub fn owner(&self) -> &TopologyRef {
        &self.owner
    }
    pub fn source_loop(&self) -> &LoopId {
        &self.source_loop
    }
    pub fn placement(&self) -> RigidPlacement {
        self.placement
    }
    pub fn frame(&self) -> Plane {
        self.frame
    }
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }
    pub fn source_domain(&self) -> SurfaceDomain {
        self.source_domain
    }
    pub fn uses(&self) -> &[TrimUse] {
        &self.uses
    }
    pub fn domain(&self) -> SurfaceDomain {
        let [u, v] = [0, 1].map(|k| {
            self.uses.iter().map(|c| c.uv().0[k]).fold(
                ParameterRange {
                    min: f64::INFINITY,
                    max: f64::NEG_INFINITY,
                },
                |r, x| ParameterRange {
                    min: r.min.min(x),
                    max: r.max.max(x),
                },
            )
        });
        SurfaceDomain { u, v }
    }

    pub fn from_body(body: &BrepBodyV2, face: &FaceId, tolerance: f64) -> R<Self> {
        check_tolerance(tolerance)?;
        super::super::validate::validate(body, tolerance)?;
        let f = body
            .faces
            .iter()
            .find(|f| &f.id == face)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(face.clone())))?;
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported(
                "requires a planar face or a separately certified analytic chart",
            ));
        };
        if !f.inner_loops.is_empty() {
            return Err(unsupported(
                "convex planar fragment cannot have inner loops",
            ));
        }
        let lid = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| unsupported("face has no outer trim"))?;
        let ring = body.loops.iter().find(|r| &r.id == lid).unwrap();
        let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
        let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
        let vertices: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
        let mut uses = Vec::new();
        for id in &ring.coedges {
            let c = coedges[id];
            let e = edges[&c.edge];
            let Curve3D::Line { start, end } = e.curve else {
                return Err(unsupported("convex planar face requires line masters"));
            };
            if !matches!(c.pcurve, PCurve2D::Line { .. }) {
                return Err(unsupported(
                    "convex planar face requires authored line pcurves",
                ));
            }
            let (a, z, t0, t1) = if c.orientation == Orientation::Forward {
                (&e.start, &e.end, e.domain.min, e.domain.max)
            } else {
                (&e.end, &e.start, e.domain.max, e.domain.min)
            };
            let vertex = |id: &VertexId| TrimVertex {
                point: vertices[id],
                origin: VertexOrigin::Authored(qualified(&body.id, TopologyId::Vertex(id.clone()))),
            };
            uses.push(TrimUse {
                rail: RailKey::Authored(qualified(&body.id, TopologyId::Edge(e.id.clone()))),
                authored_use: Some(qualified(&body.id, TopologyId::Coedge(id.clone()))),
                master: LineMaster::Interpolate { start, end },
                interval: DirectedInterval { start: t0, end: t1 },
                pcurve: c.pcurve.clone(),
                start: vertex(a),
                end: vertex(z),
            });
        }
        let patch = Self {
            owner: qualified(&body.id, TopologyId::Face(face.clone())),
            source_loop: lid.clone(),
            placement: body.placement,
            frame,
            orientation: f.orientation,
            source_domain: f.domain,
            uses,
        };
        patch.certify(tolerance)?;
        Ok(patch)
    }

    fn certify(&self, t: f64) -> R<()> {
        let n = self.uses.len();
        if n < 3 {
            return Err(unresolved("fragment has fewer than three boundary uses"));
        }
        for (i, c) in self.uses.iter().enumerate() {
            let next = &self.uses[(i + 1) % n];
            let (a, z, d) = c.uv();
            let range = c.interval.increasing();
            if c.end != next.start
                || z != next.uv().0
                || !bounded2(a)
                || !bounded2(z)
                || !good_range(d.min, d.max)
                || !bounded(d.min)
                || !bounded(d.max)
                || !good_range(range.min, range.max)
                || !c.master.exact_at(c.interval.start, c.start.point)
                || !c.master.exact_at(c.interval.end, c.end.point)
                || !lift_eq(self.frame, a, c.start.point, false)
                || !lift_eq(self.frame, z, c.end.point, false)
                || c.start.point.distance(c.end.point) <= t
            {
                return Err(unresolved(
                    "face boundary has no exact master/chart incidence",
                ));
            }
        }
        let wanted = if self.orientation == Orientation::Forward {
            Ordering::Greater
        } else {
            Ordering::Less
        };
        for (i, c) in self.uses.iter().enumerate() {
            let (a, z, _) = c.uv();
            for (j, v) in self.uses.iter().enumerate() {
                if j != i
                    && j != (i + 1) % n
                    && exact_cross(difference(z, a), difference(v.uv().0, a)) != wanted
                {
                    return Err(unsupported(
                        "authored fragment is not strictly convex in its chart",
                    ));
                }
            }
        }
        Ok(())
    }

    fn with_uses(&self, uses: Vec<TrimUse>, t: f64) -> R<Self> {
        let result = Self {
            uses,
            ..self.clone()
        };
        result.certify(t)?;
        Ok(result)
    }
}

/// Raw line and original affine UV receipt from one of the SSI branch owners.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanarLineTrace {
    pub key: SectionKey,
    pub owner: TopologyRef,
    pub origin: Vec3,
    pub direction: Vec3,
    pub uv_origin: Uv,
    pub uv_direction: Uv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartSide {
    Left,
    Right,
}
#[derive(Debug, Clone, PartialEq)]
pub enum TrimSplit {
    OneSide(ChartSide),
    Across {
        left: ConvexPlanarFragment,
        right: ConvexPlanarFragment,
        section: DirectedInterval,
    },
}

// Exact small expansions. Coordinates/parameters are bounded so exact
// products of two input floats and differences have neither underflow
// nor overflow, including the error-free FMA residual.
fn bounded(x: f64) -> bool {
    const LO: f64 = f64::from_bits((1023 - 220) << 52);
    const HI: f64 = f64::from_bits((1023 + 220) << 52);
    x == 0. || (LO..=HI).contains(&x.abs())
}
fn bounded2(p: Uv) -> bool {
    p.into_iter().all(bounded)
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn bounded3(p: Vec3) -> bool {
    xyz(p).into_iter().all(bounded)
}
fn two_sum(a: f64, b: f64) -> [f64; 2] {
    let sum = a + b;
    let bv = sum - a;
    [sum, (a - (sum - bv)) + (b - bv)]
}
fn grow(e: &mut Vec<f64>, mut x: f64) {
    for p in e.iter_mut() {
        let [sum, err] = two_sum(x, *p);
        x = sum;
        *p = err;
    }
    e.retain(|&f| f != 0.);
    if x != 0. {
        e.push(x);
    }
}
fn product(e: &mut Vec<f64>, a: f64, b: f64, s: f64) {
    let q = a * b;
    grow(e, s * a.mul_add(b, -q));
    grow(e, s * q);
}
fn affine_eq(p: f64, a: f64, d: f64, t: f64, lerp: bool) -> bool {
    let mut e = Vec::new();
    grow(&mut e, a);
    grow(&mut e, -p);
    product(&mut e, d, t, 1.);
    if lerp {
        product(&mut e, a, t, -1.);
    }
    e.is_empty()
}
fn difference(a: Uv, b: Uv) -> [[f64; 2]; 2] {
    [two_sum(a[0], -b[0]), two_sum(a[1], -b[1])]
}
fn exact_cross(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> Ordering {
    let mut e = Vec::new();
    for x in a[0] {
        for y in b[1] {
            product(&mut e, x, y, 1.);
        }
    }
    for y in a[1] {
        for x in b[0] {
            product(&mut e, y, x, -1.);
        }
    }
    e.last().copied().unwrap_or(0.).partial_cmp(&0.).unwrap()
}
fn lift_eq(f: Plane, uv: Uv, p: Vec3, direction: bool) -> bool {
    if !bounded2(uv) || ![f.origin, f.x_axis, f.y_axis, p].into_iter().all(bounded3) {
        return false;
    }
    let (o, x, y, q) = (xyz(f.origin), xyz(f.x_axis), xyz(f.y_axis), xyz(p));
    (0..3).all(|k| {
        let mut e = Vec::new();
        grow(&mut e, -q[k]);
        if !direction {
            grow(&mut e, o[k]);
        }
        product(&mut e, x[k], uv[0], 1.);
        product(&mut e, y[k], uv[1], 1.);
        e.is_empty()
    })
}
fn sub(a: Uv, b: Uv) -> Uv {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Uv, b: Uv) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn lerp(a: f64, b: f64, w: f64) -> f64 {
    (b - a).mul_add(w, a)
}

struct Hit {
    index: usize,
    master_t: f64,
    uv_t: f64,
    ssi_t: f64,
    uv: Uv,
    vertex: TrimVertex,
}
fn hit(line: &PlanarLineTrace, c: &TrimUse, index: usize) -> R<Hit> {
    let (a, z, domain) = c.uv();
    let dv = sub(z, a);
    let to_line = sub(line.uv_origin, a);
    let den = cross(dv, line.uv_direction);
    let w0 = cross(to_line, line.uv_direction) / den;
    let t0 = cross(to_line, dv) / den;
    let master = LineMaster::Affine {
        origin: line.origin,
        direction: line.direction,
    };
    for w in [w0, w0.next_down(), w0.next_up()] {
        if !(0. < w && w < 1. && bounded(w)) {
            continue;
        }
        let uv = [lerp(a[0], z[0], w), lerp(a[1], z[1], w)];
        let master_t = lerp(c.interval.start, c.interval.end, w);
        let uv_t = lerp(domain.min, domain.max, w);
        if !bounded2(uv)
            || !bounded(master_t)
            || !bounded(uv_t)
            || !affine_eq(master_t, c.interval.start, c.interval.end, w, true)
            || !affine_eq(uv_t, domain.min, domain.max, w, true)
            || ![0, 1]
                .into_iter()
                .all(|i| affine_eq(uv[i], a[i], z[i], w, true))
        {
            continue;
        }
        for ssi_t in [t0, t0.next_down(), t0.next_up()] {
            if !bounded(ssi_t)
                || ![0, 1].into_iter().all(|i| {
                    affine_eq(uv[i], line.uv_origin[i], line.uv_direction[i], ssi_t, false)
                })
            {
                continue;
            }
            let r = master.point(ssi_t);
            if master.exact_at(ssi_t, r) && c.master.exact_at(master_t, r) {
                return Ok(Hit {
                    index,
                    master_t,
                    uv_t,
                    ssi_t,
                    uv,
                    vertex: TrimVertex {
                        point: r,
                        origin: VertexOrigin::OnRail {
                            rail: c.rail.clone(),
                            parameter: master_t,
                        },
                    },
                });
            }
        }
    }
    Err(unresolved(
        "boundary hit has no exact shared master and UV parameters",
    ))
}

fn shortened(c: &TrimUse, h: &Hit, head: bool) -> TrimUse {
    let mut used = c.clone();
    let PCurve2D::Line { start, end, domain } = &mut used.pcurve else {
        unreachable!("sealed line use")
    };
    if head {
        used.end = h.vertex.clone();
        used.interval.end = h.master_t;
        *end = h.uv;
        domain.max = h.uv_t;
    } else {
        used.start = h.vertex.clone();
        used.interval.start = h.master_t;
        *start = h.uv;
        domain.min = h.uv_t;
    }
    used
}
fn branch(
    fragment: &ConvexPlanarFragment,
    a: &Hit,
    z: &Hit,
    close: TrimUse,
    t: f64,
) -> R<ConvexPlanarFragment> {
    let mut ring = vec![shortened(&fragment.uses[a.index], a, false)];
    let n = fragment.uses.len();
    let mut i = (a.index + 1) % n;
    while i != z.index {
        ring.push(fragment.uses[i].clone());
        i = (i + 1) % n;
    }
    ring.push(shortened(&fragment.uses[z.index], z, true));
    ring.push(close);
    fragment.with_uses(ring, t)
}

/// Restrict an authored analytic UV trace without sampling or phase
/// normalization. Line parameters are in its original domain; circular
/// parameters are unwrapped physical angles, with decreasing traversal
/// represented by 'reversed'. This helper alone does not certify a face.
pub fn restrict_authored_parameter_trim(
    source: &PCurve2D,
    interval: DirectedInterval,
) -> R<PCurve2D> {
    let d = interval.increasing();
    if !good_range(d.min, d.max) || !bounded(d.min) || !bounded(d.max) {
        return Err(unresolved(
            "trim interval must be a nonempty representable directed interval",
        ));
    }
    match *source {
        PCurve2D::Line { start, end, domain } => {
            if !good_range(domain.min, domain.max)
                || !bounded(domain.min)
                || !bounded(domain.max)
                || !bounded2(start)
                || !bounded2(end)
                || d.min < domain.min
                || d.max > domain.max
            {
                return Err(unsupported(
                    "line interval is outside the authored trim domain",
                ));
            }
            let evaluate = |t| {
                if t == domain.min {
                    return Ok(start);
                }
                if t == domain.max {
                    return Ok(end);
                }
                let w = (t - domain.min) / (domain.max - domain.min);
                let uv = [lerp(start[0], end[0], w), lerp(start[1], end[1], w)];
                if bounded(w)
                    && bounded2(uv)
                    && affine_eq(t, domain.min, domain.max, w, true)
                    && [0, 1]
                        .into_iter()
                        .all(|i| affine_eq(uv[i], start[i], end[i], w, true))
                {
                    Ok(uv)
                } else {
                    Err(unresolved(
                        "line subinterval has no exact authored UV restriction",
                    ))
                }
            };
            Ok(PCurve2D::Line {
                start: evaluate(interval.start)?,
                end: evaluate(interval.end)?,
                domain: d,
            })
        }
        PCurve2D::Arc {
            center,
            radius,
            angles,
            ..
        } => {
            if !center.into_iter().all(f64::is_finite)
                || !radius.is_finite()
                || radius <= 0.
                || !good_range(angles.min, angles.max)
                || d.min < angles.min
                || d.max > angles.max
            {
                return Err(unsupported(
                    "arc interval is outside the authored unwrapped angles",
                ));
            }
            Ok(PCurve2D::Arc {
                center,
                radius,
                angles: d,
                reversed: interval.start > interval.end,
            })
        }
        _ => Err(unsupported(
            "curve trim requires an exact analytic subinterval transfer",
        )),
    }
}

/// Left/right are with respect to the raw line direction in the original
/// UV chart, not a guess at the opposite solid's material side.
pub fn split_convex_planar_fragment(
    fragment: &ConvexPlanarFragment,
    trace: &PlanarLineTrace,
    tolerance: f64,
) -> R<TrimSplit> {
    check_tolerance(tolerance)?;
    if trace.owner != fragment.owner
        || trace.key.first == trace.key.second
        || !matches!(trace.key.first.entity, TopologyId::Face(_))
        || !matches!(trace.key.second.entity, TopologyId::Face(_))
        || (trace.owner != trace.key.first && trace.owner != trace.key.second)
    {
        return Err(unsupported(
            "SSI chart is not owned by the selected fragment face",
        ));
    }
    if trace.uv_direction == [0., 0.]
        || !lift_eq(fragment.frame, trace.uv_origin, trace.origin, false)
        || !lift_eq(fragment.frame, trace.uv_direction, trace.direction, true)
    {
        return Err(unresolved(
            "SSI line requires an exact affine lift in its declared chart",
        ));
    }
    let direction = [[trace.uv_direction[0], 0.], [trace.uv_direction[1], 0.]];
    let side = fragment
        .uses
        .iter()
        .map(
            |c| match exact_cross(direction, difference(c.uv().0, trace.uv_origin)) {
                Ordering::Equal => Err(unresolved(
                    "SSI line passes through an existing boundary vertex",
                )),
                Ordering::Less => Ok(ChartSide::Right),
                Ordering::Greater => Ok(ChartSide::Left),
            },
        )
        .collect::<R<Vec<_>>>()?;
    let n = side.len();
    let indices: Vec<_> = (0..n).filter(|&i| side[i] != side[(i + 1) % n]).collect();
    match indices.as_slice() {
        [] => Ok(TrimSplit::OneSide(side[0])),
        &[i, j] => {
            let ai = hit(trace, &fragment.uses[i], i)?;
            let bj = hit(trace, &fragment.uses[j], j)?;
            let (a, z) = if ai.ssi_t < bj.ssi_t {
                (ai, bj)
            } else {
                (bj, ai)
            };
            if !good_range(a.ssi_t, z.ssi_t) {
                return Err(unresolved("SSI section interval is degenerate"));
            }
            let section = DirectedInterval {
                start: a.ssi_t,
                end: z.ssi_t,
            };
            let use_ = TrimUse {
                rail: RailKey::Section(trace.key.clone()),
                authored_use: None,
                master: LineMaster::Affine {
                    origin: trace.origin,
                    direction: trace.direction,
                },
                interval: section,
                pcurve: PCurve2D::Line {
                    start: a.uv,
                    end: z.uv,
                    domain: section.increasing(),
                },
                start: a.vertex.clone(),
                end: z.vertex.clone(),
            };
            let first = branch(fragment, &a, &z, use_.clone().reverse(), tolerance)?;
            let second = branch(fragment, &z, &a, use_, tolerance)?;
            let (left, right) = if side[(a.index + 1) % n] == ChartSide::Left {
                (first, second)
            } else {
                (second, first)
            };
            Ok(TrimSplit::Across {
                left,
                right,
                section,
            })
        }
        _ => Err(unsupported(
            "strict convex fragment must have exactly two transverse boundary hits",
        )),
    }
}

#[cfg(test)]
#[path = "trim_split_tests.rs"]
mod tests;
