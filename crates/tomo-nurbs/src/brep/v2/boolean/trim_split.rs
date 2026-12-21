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
const SHARED_PARAMETER_FAILURE: &str = "boundary hit has no exact shared master and UV parameters";
const RESTRICTION_PARAMETER_FAILURE: &str = "line subinterval has no exact authored UV restriction";
pub(super) fn is_parameter_failure(error: &BrepV2Error) -> bool {
    matches!(error, BrepV2Error::UnsupportedDegeneracy { operation: OP, reason }
        if reason == SHARED_PARAMETER_FAILURE || reason == RESTRICTION_PARAMETER_FAILURE)
}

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

    /// Alternate internal rail coordinates for fully cardinal planar
    /// arrangements. The source body and authored chart stay immutable.
    /// Each original directed line is given one metric affine basis;
    /// no normalized fraction is stored in an intermediate receipt.
    pub(super) fn from_body_metric(body: &BrepBodyV2, face: &FaceId, t: f64) -> R<Self> {
        let mut patch = Self::from_body(body, face, t)?;
        for c in &mut patch.uses {
            let LineMaster::Interpolate { start, end } = c.master else {
                return Err(unsupported(
                    "metric arrangement requires original finite lines",
                ));
            };
            let a = xyz(start);
            let b = xyz(end);
            let axes = (0..3).filter(|&k| a[k] != b[k]).collect::<Vec<_>>();
            if axes.len() != 1 {
                return Err(unsupported("metric arrangement requires cardinal rails"));
            }
            let k = axes[0];
            let sign = if b[k] > a[k] { 1. } else { -1. };
            let mut origin = a;
            origin[k] = 0.;
            let mut direction = [0.; 3];
            direction[k] = sign;
            let param = |p: Vec3| sign * xyz(p)[k];
            c.master = LineMaster::Affine {
                origin: Vec3::new(origin[0], origin[1], origin[2]),
                direction: Vec3::new(direction[0], direction[1], direction[2]),
            };
            c.interval = DirectedInterval {
                start: param(c.start.point),
                end: param(c.end.point),
            };
            let PCurve2D::Line { domain, .. } = &mut c.pcurve else {
                unreachable!()
            };
            *domain = c.interval.increasing();
        }
        patch.certify(t)?;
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
// Test (out - lo) / (hi - lo) = (at - from) / (to - from)
// without forming either ratio in binary64. The same two-term differences
// and error-free product expansions as exact_cross certify the identity.
// Only the *stored* UV/master/section parameters must be representable, not
// the transient fraction along an already shortened segment.
fn fraction_eq(out: f64, lo: f64, hi: f64, at: f64, from: f64, to: f64) -> bool {
    [out, lo, hi, at, from, to].into_iter().all(bounded)
        && exact_cross(
            [two_sum(out, -lo), two_sum(at, -from)],
            [two_sum(hi, -lo), two_sum(to, -from)],
        ) == Ordering::Equal
}

fn exact_fraction_value(from: f64, to: f64, at: f64, lo: f64, hi: f64) -> Option<f64> {
    if from == to || ![from, to, at, lo, hi].into_iter().all(bounded) {
        return None;
    }
    if at == from {
        return Some(lo);
    }
    if at == to {
        return Some(hi);
    }
    // Estimate from both ends to avoid losing the candidate to cancellation.
    // Neighbors are only candidates. Exact cross multiplication alone
    // admits the value; for example a nonrepresentable result of 1/3 fails.
    let span = to - from;
    let estimates = [
        lerp(lo, hi, (at - from) / span),
        lerp(hi, lo, (to - at) / span),
    ];
    estimates
        .into_iter()
        .flat_map(|x| [x, x.next_down(), x.next_up()])
        .find(|&out| fraction_eq(out, lo, hi, at, from, to))
}

fn rational_local_hit(
    c: &TrimUse,
    line: &PlanarLineTrace,
    master: LineMaster,
    index: usize,
    estimate: f64,
) -> Option<Hit> {
    let (a, z, domain) = c.uv();
    let k = usize::from((z[1] - a[1]).abs() > (z[0] - a[0]).abs());
    if a[k] == z[k] {
        return None;
    }
    for ssi_t in [estimate, estimate.next_down(), estimate.next_up()] {
        if !bounded(ssi_t) {
            continue;
        }
        let uv = [0, 1].map(|i| line.uv_direction[i].mul_add(ssi_t, line.uv_origin[i]));
        let q = uv[k];
        if !bounded2(uv)
            || !(a[k].min(z[k]) < q && q < a[k].max(z[k]))
            || !(0..2).all(|i| {
                affine_eq(uv[i], line.uv_origin[i], line.uv_direction[i], ssi_t, false)
                    && fraction_eq(uv[i], a[i], z[i], q, a[k], z[k])
            })
        {
            continue;
        }
        let (Some(master_t), Some(uv_t)) = (
            exact_fraction_value(a[k], z[k], q, c.interval.start, c.interval.end),
            exact_fraction_value(a[k], z[k], q, domain.min, domain.max),
        ) else {
            continue;
        };
        let r = master.point(ssi_t);
        if master.exact_at(ssi_t, r) && c.master.exact_at(master_t, r) {
            return Some(Hit {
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
    None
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
    rational_local_hit(c, line, master, index, t0)
        .ok_or_else(|| unresolved(SHARED_PARAMETER_FAILURE))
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
                    let [Some(u), Some(v)] = [0, 1]
                        .map(|i| exact_fraction_value(domain.min, domain.max, t, start[i], end[i]))
                    else {
                        return Err(unresolved(RESTRICTION_PARAMETER_FAILURE));
                    };
                    Ok([u, v])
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

#[cfg(test)]
#[path = "trim_split_rational_local_tests.rs"]
mod rational_local_tests;

/// Exact freeform trim transfer over certified NURBS sections, independent of
/// the straight-line convex polygon partitioner above.
pub mod nurbs {
    use super::super::ssi_nurbs::{
        intersect_graph_patches, intersect_ruled_patches, NurbsSection, PatchBoundary,
        SplitPatchChart,
    };
    use super::{two_sum, unsupported, DirectedInterval, RailKey, SectionKey};
    use crate::brep::v2::*;
    use crate::{NurbsCurve, NurbsSurface};
    use std::collections::{BTreeMap, BTreeSet};
    type Result<T> = std::result::Result<T, BrepV2Error>;
    const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
    fn complement(x: f64) -> Result<f64> {
        let [y, rem] = two_sum(1., -x);
        if y.is_finite() && rem == 0. {
            Ok(y)
        } else {
            Err(unsupported("inexact reversed trim interval"))
        }
    }
    /// A use qualified by source body. Its absolute parameter interval follows
    /// the authored edge (not local UV or loop order).
    #[derive(Debug, Clone, PartialEq)]
    pub struct OwnedCutUse {
        pub rail: RailKey,
        pub authored_coedge: Option<TopologyRef>,
        pub interval: DirectedInterval,
    }
    #[derive(Debug, Clone, PartialEq)]
    pub struct OwnedNurbsSection {
        pub key: SectionKey,
        pub placement: RigidPlacement,
        pub geometry: NurbsSection,
        /// [operand][lower/upper UV region][ordered use]. The pcurves are in
        /// geometry.charts at the same indices; both sides share the master.
        pub uses: [[[OwnedCutUse; 4]; 2]; 2],
    }

    const CORNERS: [[f64; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    struct Bound {
        coedge: CoedgeId,
        edge: EdgeId,
        along_increasing: bool,
    }
    struct Sheet<'a> {
        surface: &'a NurbsSurface,
        bounds: [Bound; 4],
    }
    fn qualify(id: &BodyId, entity: TopologyId) -> TopologyRef {
        TopologyRef {
            body: id.clone(),
            entity,
        }
    }
    fn one<'a, T>(v: &'a [T], pred: impl Fn(&T) -> bool) -> Result<&'a T> {
        let mut iter = v.iter().filter(|e| pred(e));
        let r = iter
            .next()
            .ok_or_else(|| unsupported("missing natural patch topology reference"))?;
        if iter.next().is_some() {
            return Err(unsupported("duplicate natural patch topology reference"));
        }
        Ok(r)
    }
    // Match session identity admission before emitting body-qualified lineage.
    fn invalid_id(id: &str) -> bool {
        id.trim().is_empty() || id.chars().any(char::is_control)
    }
    fn sheet<'a>(b: &'a BrepBodyV2, id: &FaceId) -> Result<Sheet<'a>> {
        if invalid_id(&b.id.0)
            || b.shells.iter().any(|x| invalid_id(&x.id.0))
            || b.faces.iter().any(|x| invalid_id(&x.id.0))
            || b.loops.iter().any(|x| invalid_id(&x.id.0))
            || b.vertices.iter().any(|x| invalid_id(&x.id.0))
            || b.edges.iter().any(|x| invalid_id(&x.id.0))
            || b.coedges.iter().any(|x| invalid_id(&x.id.0))
            || b.shells.len() != 1
            || b.shells[0].kind != ShellKind::Open
            || b.shells[0].faces.as_slice() != [id.clone()]
            || b.faces.len() != 1
            || b.loops.len() != 1
            || b.edges.len() != 4
            || b.vertices.len() != 4
            || b.coedges.len() != 4
        {
            return Err(unsupported(
                "requires an isolated open single-face natural patch",
            ));
        }
        let f = &b.faces[0];
        let lp = &b.loops[0];
        if &f.id != id
            || !f.inner_loops.is_empty()
            || f.outer_loop.as_ref() != Some(&lp.id)
            || lp.coedges.len() != 4
            || f.domain.u != UNIT
            || f.domain.v != UNIT
            || f.orientation != Orientation::Forward
        {
            return Err(unsupported(
                "face is not a forward unit rectangle without holes",
            ));
        }
        let Surface3D::NurbsSurface { surface: s } = &f.surface else {
            return Err(unsupported("expected a NURBS patch"));
        };
        // Validate indexing before consulting any untrusted control net. The SSI
        // core subsequently certifies the complete knot/weight/rail conditions.
        if s.num_u < 2
            || s.num_v < 2
            || s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        {
            return Err(unsupported("inconsistent natural patch control net"));
        }
        let mut edges = BTreeSet::new();
        let mut vertices = BTreeSet::new();
        let mut joins = Vec::new();
        let mut bounds: [Option<Bound>; 4] = std::array::from_fn(|_| None);
        let corners = [
            s.control_points[0].pos,
            s.control_points[(s.num_u - 1) * s.num_v].pos,
            s.control_points[s.control_points.len() - 1].pos,
            s.control_points[s.num_v - 1].pos,
        ];
        for id in &lp.coedges {
            let c = one(&b.coedges, |x| &x.id == id)?;
            let e = one(&b.edges, |x| x.id == c.edge)?;
            if c.twin.is_some() || !edges.insert(&e.id) || e.domain != UNIT {
                return Err(unsupported(
                    "free boundary must use four distinct full unit master edges",
                ));
            }
            let PCurve2D::Line { start, end, domain } = &c.pcurve else {
                return Err(unsupported("authored boundary is not a natural UV segment"));
            };
            let k = (0..4)
                .find(|&k| CORNERS[k] == *start && CORNERS[(k + 1) % 4] == *end)
                .ok_or_else(|| unsupported("unexpected natural UV boundary"))?;
            if *domain != UNIT || bounds[k].is_some() {
                return Err(unsupported("duplicate/incomplete boundary domain"));
            }
            let forward = c.orientation == Orientation::Forward;
            let (lo, hi) = if forward {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            };
            let a = one(&b.vertices, |v| &v.id == lo)?;
            let z = one(&b.vertices, |v| &v.id == hi)?;
            if a.position != corners[k]
                || z.position != corners[(k + 1) % 4]
                || !vertices.insert(lo)
            {
                return Err(unsupported("natural boundary endpoint ownership mismatch"));
            }
            joins.push((lo, hi, k));
            let increasing = forward == (k < 2);
            let mut iso = match k {
                0 => crate::brep::surface_u_curve(s, 0),
                1 => crate::brep::surface_v_curve(s, s.num_u - 1),
                2 => crate::brep::surface_u_curve(s, s.num_v - 1),
                _ => crate::brep::surface_v_curve(s, 0),
            };
            if !increasing {
                iso.control_points.reverse();
                iso.knots = iso
                    .knots
                    .iter()
                    .rev()
                    .map(|&t| complement(t))
                    .collect::<Result<_>>()?;
            }
            let agrees = match &e.curve {
                Curve3D::NurbsCurve { curve } => *curve == iso,
                Curve3D::Line { start, end } => matches!(&iso.control_points[..],[p,q] if
                    iso.degree==1 && iso.knots==[0.,0.,1.,1.] && p.weight==q.weight && *start==p.pos && *end==q.pos),
                _ => false,
            };
            if !agrees {
                return Err(unsupported(
                    "authored 3D edge poles or line disagree with the full natural boundary",
                ));
            }
            bounds[k] = Some(Bound {
                coedge: c.id.clone(),
                edge: e.id.clone(),
                along_increasing: increasing,
            });
        }
        if !(0..4).all(|k| {
            joins[k].1 == joins[(k + 1) % 4].0 && (joins[k].2 + 1) % 4 == joins[(k + 1) % 4].2
        }) {
            return Err(unsupported(
                "natural boundary loop is not closed in traversal order",
            ));
        }
        // Four unique slots in a four-use ring proven above, without unchecked unwrap.
        let [Some(a), Some(c), Some(d), Some(e)] = bounds else {
            return Err(unsupported("incomplete UV rectangle"));
        };
        Ok(Sheet {
            surface: s,
            bounds: [a, c, d, e],
        })
    }
    fn uses(
        b: &BodyId,
        s: &Sheet<'_>,
        key: &SectionKey,
        chart: &SplitPatchChart,
    ) -> Result<[[OwnedCutUse; 4]; 2]> {
        let one_use = |edge: &PatchBoundary| -> Result<OwnedCutUse> {
            match edge {
                PatchBoundary::Section(o) => {
                    let (start, end) = if *o == Orientation::Forward {
                        (0., 1.)
                    } else {
                        (1., 0.)
                    };
                    Ok(OwnedCutUse {
                        rail: RailKey::Section(key.clone()),
                        authored_coedge: None,
                        interval: DirectedInterval { start, end },
                    })
                }
                PatchBoundary::UvLine { start, end } => {
                    let (k, axis) = if start[1] == 0. && end[1] == 0. {
                        (0, 0)
                    } else if start[0] == 1. && end[0] == 1. {
                        (1, 1)
                    } else if start[1] == 1. && end[1] == 1. {
                        (2, 0)
                    } else if start[0] == 0. && end[0] == 0. {
                        (3, 1)
                    } else {
                        return Err(unsupported("split boundary lost its natural edge"));
                    };
                    let owner = &s.bounds[k];
                    let source_uv = PCurve2D::Line {
                        start: CORNERS[k],
                        end: CORNERS[(k + 1) % 4],
                        domain: UNIT,
                    };
                    let chart_parameter = |v: f64| if k < 2 { Ok(v) } else { complement(v) };
                    let uv_interval = DirectedInterval {
                        start: chart_parameter(start[axis])?,
                        end: chart_parameter(end[axis])?,
                    };
                    let recovered =
                        crate::brep::v2::boolean::trim_split::restrict_authored_parameter_trim(
                            &source_uv,
                            uv_interval,
                        )?;
                    if !matches!(recovered,PCurve2D::Line{start:a,end:b,..} if a==*start && b==*end)
                    {
                        return Err(unsupported(
                            "cut UV differs from the authored edge restriction",
                        ));
                    }

                    let value = |uv: [f64; 2]| {
                        if owner.along_increasing {
                            Ok(uv[axis])
                        } else {
                            complement(uv[axis])
                        }
                    };
                    Ok(OwnedCutUse {
                        rail: RailKey::Authored(qualify(b, TopologyId::Edge(owner.edge.clone()))),
                        authored_coedge: Some(qualify(b, TopologyId::Coedge(owner.coedge.clone()))),
                        interval: DirectedInterval {
                            start: value(*start)?,
                            end: value(*end)?,
                        },
                    })
                }
            }
        };
        let lp = |i: usize| -> Result<[OwnedCutUse; 4]> {
            let [a, b, c, d] = &chart.loops[i];
            Ok([one_use(a)?, one_use(b)?, one_use(c)?, one_use(d)?])
        };
        Ok([lp(0)?, lp(1)?])
    }

    /// Topology-owned intersection and UV face subdivision for two natural sheets
    /// in the same rigid frame. Preserve authored edge/coedge IDs and intervals
    /// using the Wave 3 trim-split provenance types. Returns four trim fragments,
    /// not a stitched solid; partial existing trims are explicitly refused.
    pub fn split_ruled_faces(
        a: &BrepBodyV2,
        af: &FaceId,
        b: &BrepBodyV2,
        bf: &FaceId,
    ) -> Result<Option<OwnedNurbsSection>> {
        if a.id == b.id || a.placement != b.placement {
            return Err(unsupported(
                "requires distinct source bodies in the same rigid frame",
            ));
        }
        let (sa, sb) = (sheet(a, af)?, sheet(b, bf)?);
        let Some(geometry) = intersect_ruled_patches(sa.surface, sb.surface)? else {
            return Ok(None);
        };
        owned_section([a, b], [af, bf], [&sa, &sb], geometry).map(Some)
    }
    fn owned_section(
        [a, b]: [&BrepBodyV2; 2],
        [af, bf]: [&FaceId; 2],
        [sa, sb]: [&Sheet<'_>; 2],
        geometry: NurbsSection,
    ) -> Result<OwnedNurbsSection> {
        let key = SectionKey {
            first: qualify(&a.id, TopologyId::Face(af.clone())),
            second: qualify(&b.id, TopologyId::Face(bf.clone())),
            branch: 0,
        };
        let uses = [
            uses(&a.id, sa, &key, &geometry.charts[0])?,
            uses(&b.id, sb, &key, &geometry.charts[1])?,
        ];
        Ok(OwnedNurbsSection {
            key,
            placement: a.placement,
            geometry,
            uses,
        })
    }

    /// Materialized split sheets. The edge IDs are qualified by each result
    /// body's ID and indexed as receipt.uses[operand][region][boundary].
    #[derive(Debug, Clone, PartialEq)]
    pub struct SplitSheetBodies {
        pub receipt: OwnedNurbsSection,
        pub sheets: [[BrepBodyV2; 2]; 2],
        pub edge_ids: [[[EdgeId; 4]; 2]; 2],
        /// Complete body-qualified ancestry for the operation which replaces both
        /// input sheets by the four outputs. Coincident seams in distinct sheets
        /// are deliberately distinct topology. Not a Boolean solid classification.
        pub evolution: TopologyEvolution,
    }

    /// Materialize the two sides of each certified split as four editable open
    /// B-Rep sheets. On the lower side S(t,w) = A(t)+w*(M(t)-A(t)); on the
    /// upper side S(t,w) = M(t)+w*(B(t)-M(t)). The two rails and M(t) share
    /// their knots/weights, so each is exactly a degree-(p,1) tensor product.
    /// This changes the interior UV map, not the 3D surface or the split curve.
    /// No stitching, volume classification or claim of a closed Boolean.
    pub fn split_ruled_face_bodies(
        a: &BrepBodyV2,
        af: &FaceId,
        b: &BrepBodyV2,
        bf: &FaceId,
        ids: [[BodyId; 2]; 2],
        tolerance: f64,
    ) -> Result<Option<SplitSheetBodies>> {
        check_outputs(a, b, &ids, tolerance)?;
        let Some(receipt) = split_ruled_faces(a, af, b, bf)? else {
            return Ok(None);
        };
        let Curve3D::NurbsCurve { curve: master } = &receipt.geometry.master else {
            return Err(unsupported("section has no NURBS master"));
        };
        let one_piece = |surface: &NurbsSurface, side: usize, id: BodyId| -> Result<BrepBodyV2> {
            let rail = NurbsCurve::new(
                surface.degree_u,
                surface.knots_u.clone(),
                surface
                    .control_points
                    .chunks_exact(2)
                    .map(|row| row[side])
                    .collect(),
                false,
            )?;
            let profiles = if side == 0 {
                [rail, master.clone()]
            } else {
                [master.clone(), rail]
            };
            let mut piece = crate::brep::v2::sweep_extrude::create_loft(id, &profiles, tolerance)?;
            piece.placement = receipt.placement;
            crate::brep::v2::validate::validate(&piece, tolerance)?;
            Ok(piece)
        };
        let two = |body: &BrepBodyV2, ids: [BodyId; 2]| -> Result<[BrepBodyV2; 2]> {
            let Surface3D::NurbsSurface { surface: s } = &body.faces[0].surface else {
                return Err(unsupported("source surface changed"));
            };
            let [x, y] = ids;
            Ok([one_piece(s, 0, x)?, one_piece(s, 1, y)?])
        };
        let [ia, ib] = ids;
        let sheets = [two(a, ia)?, two(b, ib)?];
        finish(a, b, receipt, sheets).map(Some)
    }
    fn check_outputs(
        a: &BrepBodyV2,
        b: &BrepBodyV2,
        ids: &[[BodyId; 2]; 2],
        tolerance: f64,
    ) -> Result<()> {
        let mut unique = BTreeSet::from([&a.id, &b.id]);
        if !tolerance.is_finite() || tolerance <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "tolerance",
                reason: "expected a positive finite length".into(),
            });
        }
        if ids
            .iter()
            .flatten()
            .any(|id| invalid_id(&id.0) || !unique.insert(id))
        {
            return Err(BrepV2Error::InvalidParameter {
                field: "result body ids",
                reason: "four nonempty new distinct IDs required".into(),
            });
        }
        Ok(())
    }
    fn finish(
        a: &BrepBodyV2,
        b: &BrepBodyV2,
        receipt: OwnedNurbsSection,
        sheets: [[BrepBodyV2; 2]; 2],
    ) -> Result<SplitSheetBodies> {
        let edge_list = |piece: &BrepBodyV2| -> Result<[EdgeId; 4]> {
            let at = |i: usize| -> Result<EdgeId> {
                let c = one(&piece.coedges, |c| {
                    matches!(
            &c.pcurve,PCurve2D::Line{start,end,domain} if *start==CORNERS[i] && *end==CORNERS[(i+1)%4] && *domain==UNIT)
                })?;
                Ok(c.edge.clone())
            };
            Ok([at(0)?, at(1)?, at(2)?, at(3)?])
        };
        let edge_ids = [
            [edge_list(&sheets[0][0])?, edge_list(&sheets[0][1])?],
            [edge_list(&sheets[1][0])?, edge_list(&sheets[1][1])?],
        ];
        // All four copies of the section must be restrictions of exactly
        // the same master curve in the same parameterization. Endpoint or
        // sample agreement cannot establish ownership of an interior trim.
        for (op, pair) in sheets.iter().enumerate() {
            for (side, sheet) in pair.iter().enumerate() {
                let slot = if side == 0 { 2 } else { 0 };
                let cut_edge = one(&sheet.edges, |e| e.id == edge_ids[op][side][slot])?;
                if cut_edge.curve != receipt.geometry.master || cut_edge.domain != UNIT {
                    return Err(unsupported(
                        "materialized trim changed the certified section master",
                    ));
                }
            }
        }
        let evolution = split_ancestry([a, b], &sheets, &receipt, &edge_ids)?;
        Ok(SplitSheetBodies {
            evolution,
            receipt,
            sheets,
            edge_ids,
        })
    }

    /// Split two natural freeform graph faces along the certified common
    /// iso-parameter. Unlike a ruled loft, the exact tensor-product restriction
    /// preserves any admitted V curvature. Outputs are four *open faces*.
    pub fn split_graph_face_bodies(
        a: &BrepBodyV2,
        af: &FaceId,
        b: &BrepBodyV2,
        bf: &FaceId,
        ids: [[BodyId; 2]; 2],
        tolerance: f64,
    ) -> Result<Option<SplitSheetBodies>> {
        check_outputs(a, b, &ids, tolerance)?;
        if a.id == b.id || a.placement != b.placement {
            return Err(unsupported(
                "requires distinct graph sheets in the same rigid frame",
            ));
        }
        let (sa, sb) = (sheet(a, af)?, sheet(b, bf)?);
        let Some(cut) = intersect_graph_patches(sa.surface, sb.surface)? else {
            return Ok(None);
        };
        let receipt = owned_section([a, b], [af, bf], [&sa, &sb], cut.geometry)?;
        let [[al, au], [bl, bu]] = cut.pieces;
        let [[ali, aui], [bli, bui]] = ids;
        let piece = |id, s| -> Result<BrepBodyV2> {
            let mut out = graph_patch_body(id, s, tolerance)?;
            out.placement = receipt.placement;
            Ok(out)
        };
        let sheets = [
            [piece(ali, al)?, piece(aui, au)?],
            [piece(bli, bl)?, piece(bui, bu)?],
        ];
        finish(a, b, receipt, sheets).map(Some)
    }

    fn graph_patch_body(id: BodyId, s: NurbsSurface, t: f64) -> Result<BrepBodyV2> {
        // Never index malformed control nets before verifying their shape.
        if s.num_u < 2
            || s.num_v < 2
            || s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        {
            return Err(unsupported("invalid graph control net"));
        }
        use crate::brep::{surface_u_curve as u, surface_v_curve as v};
        let edges = [u(&s, 0), v(&s, s.num_u - 1), u(&s, s.num_v - 1), v(&s, 0)];
        let corners = [
            0,
            (s.num_u - 1) * s.num_v,
            s.control_points.len() - 1,
            s.num_v - 1,
        ]
        .map(|i| s.control_points[i].pos);
        let supports = edges.map(|curve| (Curve3D::NurbsCurve { curve }, UNIT));
        let body = crate::brep::v2::sweep_extrude::patch(
            id,
            Surface3D::NurbsSurface { surface: s },
            SurfaceDomain { u: UNIT, v: UNIT },
            corners,
            supports,
            t,
        )?;
        crate::brep::v2::validate::validate(&body, t)?;
        Ok(body)
    }

    /// All lineage is matched by the retained authored-use interval. No point
    /// proximity or coincident XYZ coordinates are used to infer topology.
    fn split_ancestry(
        sources: [&BrepBodyV2; 2],
        outputs: &[[BrepBodyV2; 2]; 2],
        cut: &OwnedNurbsSection,
        rims: &[[[EdgeId; 4]; 2]; 2],
    ) -> Result<TopologyEvolution> {
        use TopologyId as T;
        let mut evo = TopologyEvolution::default();
        for (op, src) in sources.into_iter().enumerate() {
            let mut descendants = BTreeMap::<TopologyId, BTreeSet<(BodyId, TopologyId)>>::new();
            for (side, dst) in outputs[op].iter().enumerate() {
                let mut attributed = BTreeSet::new();
                let mut link = |old: TopologyId, new: TopologyId| {
                    attributed.insert(new.clone());
                    descendants
                        .entry(old)
                        .or_default()
                        .insert((dst.id.clone(), new));
                };
                link(T::Body(src.id.clone()), T::Body(dst.id.clone()));
                link(
                    T::Shell(src.shells[0].id.clone()),
                    T::Shell(dst.shells[0].id.clone()),
                );
                link(
                    T::Face(src.faces[0].id.clone()),
                    T::Face(dst.faces[0].id.clone()),
                );
                link(
                    T::Loop(src.loops[0].id.clone()),
                    T::Loop(dst.loops[0].id.clone()),
                );
                for (i, u) in cut.uses[op][side].iter().enumerate() {
                    let RailKey::Authored(ref edge_ref) = u.rail else {
                        continue;
                    };
                    let T::Edge(old_id) = &edge_ref.entity else {
                        return Err(unsupported("missing authored edge lineage"));
                    };
                    let old = one(&src.edges, |e| &e.id == old_id)?;
                    let new = one(&dst.edges, |e| e.id == rims[op][side][i])?;
                    let co = one(&dst.coedges, |c| c.edge == new.id)?;
                    let old_co = u
                        .authored_coedge
                        .as_ref()
                        .ok_or_else(|| unsupported("missing authored use"))?;
                    link(T::Edge(old.id.clone()), T::Edge(new.id.clone()));
                    link(old_co.entity.clone(), T::Coedge(co.id.clone()));
                    let (first, last) = if co.orientation == Orientation::Forward {
                        (&new.start, &new.end)
                    } else {
                        (&new.end, &new.start)
                    };
                    for (t, v) in [(u.interval.start, first), (u.interval.end, last)] {
                        let before = if t == 0. {
                            &old.start
                        } else if t == 1. {
                            &old.end
                        } else {
                            continue;
                        };
                        link(T::Vertex(before.clone()), T::Vertex(v.clone()));
                    }
                }
                // Entities with no antecedent: the actual intersection master,
                // its directed use, and its two endpoints on this output sheet.
                for t in dst
                    .edges
                    .iter()
                    .map(|x| T::Edge(x.id.clone()))
                    .chain(dst.coedges.iter().map(|x| T::Coedge(x.id.clone())))
                    .chain(dst.vertices.iter().map(|x| T::Vertex(x.id.clone())))
                {
                    if !attributed.contains(&t) {
                        evo.created.push(qualify(&dst.id, t));
                    }
                }
            }
            for (old, children) in descendants {
                let from = qualify(&src.id, old);
                let mut children = children
                    .into_iter()
                    .map(|(body, entity)| TopologyRef { body, entity });
                if children.len() == 1 {
                    let to = children
                        .next()
                        .ok_or_else(|| unsupported("empty trim lineage"))?;
                    evo.preserved.push(PreservedTopology { from, to });
                } else {
                    evo.split.push(SplitTopology {
                        from,
                        into: children.collect(),
                    });
                }
            }
        }
        Ok(evo)
    }
}
#[cfg(test)]
#[path = "trim_nurbs_owned_tests.rs"]
mod trim_nurbs_owned_tests;
