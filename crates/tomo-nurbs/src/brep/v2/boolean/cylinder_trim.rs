//! Bounded constant-V trimming of an actual periodic cylinder wall.
//! Retain the two distinct directed uses of the same seam. A cut receipt
//! carries an exact section circle; it neither synthesizes a primitive
//! nor assumes that any finite cutter face covers that circle.
use super::super::*;
use super::ssi_analytic::{SsiBranch, SsiConicKind, SsiCurve, SsiParameterMap, SsiPlaneMap};
use super::trim_split::{DirectedInterval, RailKey, SectionKey, TrimVertex, VertexOrigin};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "boolean.cylinder_trim";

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
fn good_range(d: ParameterRange) -> bool {
    d.min < d.max && bounded(d.min) && bounded(d.max)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallSlot {
    LowerRim,
    SeamHi,
    UpperRim,
    SeamLo,
}
impl WallSlot {
    const ALL: [Self; 4] = [Self::LowerRim, Self::SeamHi, Self::UpperRim, Self::SeamLo];
    fn meridian(self) -> bool {
        matches!(self, Self::SeamHi | Self::SeamLo)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CylinderTrimUse {
    pub slot: WallSlot,
    pub rail: RailKey,
    pub authored_use: Option<TopologyRef>,
    pub authored_twin: Option<TopologyRef>,
    pub master: Curve3D,
    pub interval: DirectedInterval,
    pub pcurve: PCurve2D,
    pub start: TrimVertex,
    pub end: TrimVertex,
}
impl CylinderTrimUse {
    fn uv(&self) -> ([f64; 2], [f64; 2], ParameterRange) {
        let PCurve2D::Line { start, end, domain } = self.pcurve else {
            unreachable!("sealed cylindrical iso-line receipt");
        };
        (start, end, domain)
    }
}

/// Two charts owned by one cylindrical support; sections still need cap or
/// reciprocal wall owners before an assembler can publish a closed body.
#[derive(Debug, Clone, PartialEq)]
pub struct CylinderWallFragment {
    owner: TopologyRef,
    source_loop: LoopId,
    placement: RigidPlacement,
    frame: Plane,
    radius: f64,
    orientation: Orientation,
    domain: SurfaceDomain,
    uses: Vec<CylinderTrimUse>,
}
impl CylinderWallFragment {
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
    pub fn radius(&self) -> f64 {
        self.radius
    }
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }
    pub fn domain(&self) -> SurfaceDomain {
        self.domain
    }
    pub fn uses(&self) -> &[CylinderTrimUse] {
        &self.uses
    }

    fn slot(&self, slot: WallSlot) -> &CylinderTrimUse {
        self.uses.iter().find(|c| c.slot == slot).unwrap()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CylinderSection {
    key: SectionKey,
    plane_owner: TopologyRef,
    plane_map: SsiPlaneMap,
    master: Curve3D,
    u_range: ParameterRange,
    axial: f64,
    seam: TrimVertex,
}
impl CylinderSection {
    pub fn key(&self) -> &SectionKey {
        &self.key
    }
    pub fn plane_owner(&self) -> &TopologyRef {
        &self.plane_owner
    }
    pub fn plane_map(&self) -> SsiPlaneMap {
        self.plane_map
    }
    pub fn master(&self) -> &Curve3D {
        &self.master
    }
    pub fn u_range(&self) -> ParameterRange {
        self.u_range
    }
    pub fn axial(&self) -> f64 {
        self.axial
    }
    pub fn seam(&self) -> &TrimVertex {
        &self.seam
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CylinderWallSplit {
    pub below: CylinderWallFragment,
    pub above: CylinderWallFragment,
    pub section: CylinderSection,
}

fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn vec3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}

// Error-free terms stay normal (or exactly zero) in this exponent band.
fn bounded(x: f64) -> bool {
    const LO: f64 = f64::from_bits((1023 - 200) << 52);
    const HI: f64 = f64::from_bits((1023 + 200) << 52);
    x == 0. || (LO..=HI).contains(&x.abs())
}
fn two_sum(a: f64, b: f64) -> [f64; 2] {
    let sum = a + b;
    let bv = sum - a;
    [sum, (a - (sum - bv)) + (b - bv)]
}
fn grow(e: &mut Vec<f64>, mut x: f64) {
    for p in e.iter_mut() {
        let [s, r] = two_sum(x, *p);
        x = s;
        *p = r;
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
fn affine(a: f64, b: f64, t: f64, lerp: bool) -> R<f64> {
    if ![a, b, t].into_iter().all(bounded) {
        return Err(unresolved(
            "cylinder chart lies outside the exact arithmetic bounds",
        ));
    }
    let y = if lerp {
        (b - a).mul_add(t, a)
    } else {
        b.mul_add(t, a)
    };
    if !bounded(y) {
        return Err(unresolved(
            "cylinder chart result exceeds exact arithmetic bounds",
        ));
    }
    let mut e = Vec::new();
    grow(&mut e, a);
    grow(&mut e, -y);
    product(&mut e, b, t, 1.);
    if lerp {
        product(&mut e, a, t, -1.);
    }
    if !e.is_empty() {
        return Err(unresolved(
            "cylinder section or seam has no exact Binary64 coefficient",
        ));
    }
    Ok(y)
}
fn affine3(a: Vec3, b: Vec3, t: f64, lerp: bool) -> R<Vec3> {
    let (a, b) = (xyz(a), xyz(b));
    Ok(vec3([
        affine(a[0], b[0], t, lerp)?,
        affine(a[1], b[1], t, lerp)?,
        affine(a[2], b[2], t, lerp)?,
    ]))
}
fn dot_diff_zero(a: Vec3, z: Vec3, n: Vec3) -> bool {
    if ![a, z, n].into_iter().flat_map(xyz).all(bounded) {
        return false;
    }
    let mut e = Vec::new();
    for ((a, z), n) in xyz(a).into_iter().zip(xyz(z)).zip(xyz(n)) {
        for q in two_sum(a, -z) {
            product(&mut e, q, n, 1.);
        }
    }
    e.is_empty()
}

// Recognize symbolic cardinal seam witnesses without evaluating sin(TAU).
// Keep source U unchanged; the phase is used only to prove 3D incidence.
fn cardinal_phase(u: ParameterRange) -> R<u8> {
    if !good_range(u) || affine(u.min, TAU, 1., false)? != u.max {
        return Err(unsupported("wall domain is not one exact authored turn"));
    }
    (-12i32..=12)
        .find(|k| f64::from(*k) * FRAC_PI_2 == u.min)
        .map(|k| k.rem_euclid(4) as u8)
        .ok_or_else(|| unsupported("wall seam requires a certified exact cardinal phase"))
}
fn radial(cosine: Vec3, sine: Vec3, phase: u8) -> Vec3 {
    match phase {
        0 => cosine,
        1 => sine,
        2 => -cosine,
        _ => -sine,
    }
}
fn exact_fraction(a: f64, z: f64, p: f64) -> R<f64> {
    let x = (p - a) / (z - a);
    for x in [x, x.next_down(), x.next_up()] {
        if 0. < x && x < 1. && affine(a, z, x, true).is_ok_and(|q| q == p) {
            return Ok(x);
        }
    }
    Err(unresolved(
        "cut does not have an exact parameter on the authored seam",
    ))
}
fn line_at(c: &Curve3D, t: f64) -> R<Vec3> {
    let Curve3D::Line { start, end } = *c else {
        return Err(unsupported("meridian uses must share a line basis"));
    };
    affine3(start, end, t, true)
}
fn authored_interval(e: &Edge, c: &Coedge) -> DirectedInterval {
    match c.orientation {
        Orientation::Forward => DirectedInterval {
            start: e.domain.min,
            end: e.domain.max,
        },
        Orientation::Reversed => DirectedInterval {
            start: e.domain.max,
            end: e.domain.min,
        },
    }
}

fn source_wall(
    body: &BrepBodyV2,
    id: &FaceId,
    t: f64,
) -> R<(CylinderWallFragment, Vec3, Vec3, u8)> {
    super::super::validate::validate(body, t)?;
    let face = body
        .faces
        .iter()
        .find(|f| &f.id == id)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(id.clone())))?;
    let Surface3D::Cylinder { frame, radius } = face.surface else {
        return Err(unsupported("selected face is not a cylinder wall"));
    };
    if face.orientation != Orientation::Forward
        || !face.inner_loops.is_empty()
        || !good_range(face.domain.v)
        || !bounded(radius)
        || radius <= t
    {
        return Err(unsupported(
            "requires an outward full cylindrical wall with finite axial domain",
        ));
    }
    let u = face.domain.u;
    let v = face.domain.v;
    let phase = cardinal_phase(u)?;
    let x = affine3(Vec3::zero(), frame.x_axis, radius, false)?;
    let y = affine3(Vec3::zero(), frame.y_axis, radius, false)?;
    let phase_radial = radial(x, y, phase);
    let centers = [v.min, v.max].map(|v| affine3(frame.origin, frame.normal, v, false));
    let [c0, c1] = centers;
    let (c0, c1) = (c0?, c1?);
    let p0 = affine3(c0, phase_radial, 1., false)?;
    let p1 = affine3(c1, phase_radial, 1., false)?;
    let (ulo, uhi, vlo, vhi) = (u.min, u.max, v.min, v.max);
    let charts = [
        ([ulo, vlo], [uhi, vlo], p0, p0),
        ([uhi, vlo], [uhi, vhi], p0, p1),
        ([uhi, vhi], [ulo, vhi], p1, p1),
        ([ulo, vhi], [ulo, vlo], p1, p0),
    ];
    let lid = face
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported("cylinder wall has no owned loop"))?;
    let loop_ = body.loops.iter().find(|l| &l.id == lid).unwrap();
    if loop_.coedges.len() != 4 {
        return Err(unsupported(
            "requires the two rim and two seam uses on one wall loop",
        ));
    }
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let vertices: BTreeMap<_, _> = body.vertices.iter().map(|p| (&p.id, p.position)).collect();
    let mut uses = vec![];
    for id in &loop_.coedges {
        let co = coedges[id];
        let e = edges[&co.edge];
        let PCurve2D::Line { start, end, domain } = co.pcurve else {
            return Err(unsupported(
                "cylinder wall UV uses must be authored iso-lines",
            ));
        };
        let k = charts
            .iter()
            .position(|&(a, z, _, _)| (a, z) == (start, end))
            .ok_or_else(|| unsupported("wrong or displaced full-turn wall trim"))?;
        if !good_range(domain) || !good_range(e.domain) {
            return Err(unresolved(
                "wall chart or edge intervals are not finite and increasing",
            ));
        }
        let slot = WallSlot::ALL[k];
        let (u0, u1, p, q) = charts[k];
        let interval = authored_interval(e, co);
        let (a, z) = if co.orientation == Orientation::Forward {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        };
        let vertex = |id: &VertexId| TrimVertex {
            point: vertices[id],
            origin: VertexOrigin::Authored(qualified(&body.id, TopologyId::Vertex(id.clone()))),
        };
        let (start, end) = (vertex(a), vertex(z));
        if start.point != p || end.point != q {
            return Err(unresolved(
                "authored wall vertices do not lie on the exact seam and rims",
            ));
        }
        if slot.meridian() {
            if line_at(&e.curve, interval.start)? != p || line_at(&e.curve, interval.end)? != q {
                return Err(unsupported(
                    "seam master endpoints disagree with their owned chart",
                ));
            }
        } else {
            let ring_frame = Plane {
                origin: if slot == WallSlot::LowerRim { c0 } else { c1 },
                ..frame
            };
            if a != z
                || e.curve
                    != (Curve3D::Circle {
                        frame: ring_frame,
                        radius,
                    })
                || [interval.start, interval.end] != [u0[0], u1[0]]
            {
                return Err(unsupported(
                    "owned rim requires the same exact circle basis and unwrapped U",
                ));
            }
        }
        uses.push(CylinderTrimUse {
            slot,
            rail: RailKey::Authored(qualified(&body.id, TopologyId::Edge(e.id.clone()))),
            authored_use: Some(qualified(&body.id, TopologyId::Coedge(co.id.clone()))),
            authored_twin: co
                .twin
                .as_ref()
                .map(|twin| qualified(&body.id, TopologyId::Coedge(twin.clone()))),
            master: e.curve.clone(),
            interval,
            pcurve: co.pcurve.clone(),
            start,
            end,
        });
    }
    let wall = CylinderWallFragment {
        owner: qualified(&body.id, TopologyId::Face(face.id.clone())),
        source_loop: lid.clone(),
        placement: body.placement,
        frame,
        radius,
        orientation: face.orientation,
        domain: face.domain,
        uses,
    };
    certify_cycle(&wall)?;
    let hi = wall.slot(WallSlot::SeamHi);
    let lo = wall.slot(WallSlot::SeamLo);
    if hi.rail != lo.rail
        || hi.authored_use != lo.authored_twin
        || lo.authored_use != hi.authored_twin
        || hi.interval.start != lo.interval.end
        || hi.interval.end != lo.interval.start
        || wall.slot(WallSlot::LowerRim).rail == wall.slot(WallSlot::UpperRim).rail
    {
        return Err(unsupported(
            "wall must have two reciprocal uses of the same authored seam",
        ));
    }
    Ok((wall, x, y, phase))
}

fn certify_cycle(wall: &CylinderWallFragment) -> R<()> {
    let n = wall.uses.len();
    debug_assert_eq!(n, 4);
    let first = WallSlot::ALL
        .iter()
        .position(|&k| k == wall.uses[0].slot)
        .unwrap();
    for (i, c) in wall.uses.iter().enumerate() {
        let next = &wall.uses[(i + 1) % n];
        if c.slot != WallSlot::ALL[(first + i) % n]
            || c.end != next.start
            || c.uv().1 != next.uv().0
        {
            return Err(unsupported(
                "owned cylinder wall cycle has a wrong use, seam vertex, or UV successor",
            ));
        }
    }
    Ok(())
}

fn clip_seam(
    c: &CylinderTrimUse,
    v: f64,
    cut: &TrimVertex,
    t: f64,
    head: bool,
) -> R<CylinderTrimUse> {
    let (a, z, d) = c.uv();
    let w = exact_fraction(a[1], z[1], v)?;
    let master_t = affine(c.interval.start, c.interval.end, w, true)?;
    let uv_t = affine(d.min, d.max, w, true)?;
    if master_t != t || line_at(&c.master, master_t)? != cut.point {
        return Err(unresolved(
            "the two authored seam charts do not agree on the SSI section vertex",
        ));
    }
    let mut out = c.clone();
    if head {
        out.end = cut.clone();
        out.interval.end = t;
        out.pcurve = PCurve2D::Line {
            start: a,
            end: [a[0], v],
            domain: ParameterRange {
                min: d.min,
                max: uv_t,
            },
        };
    } else {
        out.start = cut.clone();
        out.interval.start = t;
        out.pcurve = PCurve2D::Line {
            start: [a[0], v],
            end: z,
            domain: ParameterRange {
                min: uv_t,
                max: d.max,
            },
        };
    }
    Ok(out)
}

/// Serialization may not represent the selected cut as a fraction of
/// the *old* seam interval. The straight segment itself remains exact:
/// use its two certified anchors as the new affine basis, not a snapped
/// old parameter. Both directed uses independently get the same master.
fn rebased_seam(c: &CylinderTrimUse, v: f64, cut: &TrimVertex, head: bool) -> CylinderTrimUse {
    let (a, z, _) = c.uv();
    let mut out = c.clone();
    let (first, last) = if head {
        out.end = cut.clone();
        (a, [a[0], v])
    } else {
        out.start = cut.clone();
        ([a[0], v], z)
    };
    let forward = c.interval.start < c.interval.end;
    let (start, end) = if forward {
        (out.start.point, out.end.point)
    } else {
        (out.end.point, out.start.point)
    };
    out.master = Curve3D::Line { start, end };
    out.interval = if forward {
        DirectedInterval { start: 0., end: 1. }
    } else {
        DirectedInterval { start: 1., end: 0. }
    };
    out.pcurve = PCurve2D::Line {
        start: first,
        end: last,
        domain: ParameterRange { min: 0., max: 1. },
    };
    out
}

fn section_use(section: &CylinderSection, upper: bool) -> CylinderTrimUse {
    let (u0, u1) = (section.u_range.min, section.u_range.max);
    let (start, end) = if upper { (u1, u0) } else { (u0, u1) };
    CylinderTrimUse {
        slot: if upper {
            WallSlot::UpperRim
        } else {
            WallSlot::LowerRim
        },
        rail: RailKey::Section(section.key.clone()),
        authored_use: None,
        authored_twin: None,
        master: section.master.clone(),
        interval: DirectedInterval { start, end },
        pcurve: PCurve2D::Line {
            start: [start, section.axial],
            end: [end, section.axial],
            // The circle owns the unwrapped angular domain above. The
            // new (u,v) LINE is an independent, unit-parameter pcurve,
            // like all analytic cylinder rails in the native STEP profile.
            domain: ParameterRange { min: 0., max: 1. },
        },
        start: section.seam.clone(),
        end: section.seam.clone(),
    }
}

/// Cut the actual periodic wall by a certified SSI circle strictly inside
/// its native V range. The operation is local and non-mutating. Selection
/// and coverage by a *finite* opposing face remain separate proofs.
pub fn split_cylinder_wall(
    body: &BrepBodyV2,
    face: &FaceId,
    branch: &SsiBranch,
    branch_index: u32,
    tolerance: f64,
) -> R<CylinderWallSplit> {
    let (wall, x, y, phase) = source_wall(body, face, tolerance)?;
    let ci = branch
        .charts
        .iter()
        .position(|c| c.owner == wall.owner)
        .ok_or_else(|| unsupported("SSI has no chart owned by the selected wall"))?;
    let SsiParameterMap::CylinderAngular { axial: [v, av, bv] } = branch.charts[ci].map else {
        return Err(unsupported(
            "SSI cylinder chart does not carry native angular parameters",
        ));
    };
    let SsiParameterMap::Plane(plane_map) = branch.charts[1 - ci].map else {
        return Err(unsupported(
            "constant-V section requires a second plane owner",
        ));
    };
    if branch.charts[1 - ci].owner == wall.owner
        || !matches!(branch.charts[1 - ci].owner.entity, TopologyId::Face(_))
        || av != 0.
        || bv != 0.
        || !bounded(v)
    {
        return Err(unsupported(
            "SSI chart is not a perpendicular constant-V cut",
        ));
    }
    let SsiCurve::Conic {
        kind: SsiConicKind::Circle,
        center,
        cosine,
        sine,
    } = branch.curve
    else {
        return Err(unsupported(
            "constant-V cylinder section requires the SSI circle",
        ));
    };
    if center != affine3(wall.frame.origin, wall.frame.normal, v, false)?
        || cosine != x
        || sine != y
    {
        return Err(unsupported(
            "SSI circle does not retain the exact wall frame, radius, and phase",
        ));
    }
    let plane = plane_map.chart();
    let ax = wall.frame.normal;
    if !dot_diff_zero(plane.x_axis, Vec3::zero(), ax)
        || !dot_diff_zero(plane.y_axis, Vec3::zero(), ax)
        || !dot_diff_zero(plane.origin, center, ax)
    {
        return Err(unsupported(
            "SSI plane does not support the exact perpendicular cut circle",
        ));
    }

    let vr = wall.domain.v;
    let (low, high) = ((v - vr.min).next_down(), (vr.max - v).next_down());
    if low < -tolerance || high < -tolerance {
        return Err(unsupported("SSI circle lies outside the finite wall"));
    }
    if low <= tolerance || high <= tolerance {
        return Err(unresolved(
            "SSI circle meets or lies within tolerance of a wall rim",
        ));
    }
    let seam = wall.slot(WallSlot::SeamHi);
    let point = affine3(center, radial(cosine, sine, phase), 1., false)?;
    let key = SectionKey {
        first: branch.charts[0].owner.clone(),
        second: branch.charts[1].owner.clone(),
        branch: branch_index,
    };
    // Keep the authored master and original parameterization whenever
    // they can express the exact anchor in both reciprocal UV charts.
    let restricted = (|| -> R<(f64, TrimVertex)> {
        let w = exact_fraction(vr.min, vr.max, v)?;
        let t = affine(seam.interval.start, seam.interval.end, w, true)?;
        if point != line_at(&seam.master, t)? {
            return Err(unresolved("authored seam does not hit the exact SSI circle"));
        }
        let cut = TrimVertex {
            point,
            origin: VertexOrigin::OnRail { rail: seam.rail.clone(), parameter: t },
        };
        for slot in [WallSlot::SeamHi, WallSlot::SeamLo] {
            let c = wall.slot(slot);
            clip_seam(c, v, &cut, t, true)?;
            clip_seam(c, v, &cut, t, false)?;
        }
        Ok((t, cut))
    })();
    let (old_parameter, seam) = match restricted {
        Ok((t, cut)) => (Some(t), cut),
        Err(BrepV2Error::UnsupportedDegeneracy { .. }) => {
            // Source-wall certification already proved the reciprocal
            // straight seam has the authored axial endpoints and direction.
            // This intersection lies exactly on that line and the new
            // section circle. Record its actual parameter on the circle
            // instead of fabricating a non-representable old parameter.
            (None, TrimVertex {
                point,
                origin: VertexOrigin::OnRail {
                    rail: RailKey::Section(key.clone()),
                    parameter: wall.domain.u.min,
                },
            })
        }
        Err(e) => return Err(e),
    };
    let section = CylinderSection {
        key,
        plane_owner: branch.charts[1 - ci].owner.clone(),
        plane_map,
        master: Curve3D::Circle {
            frame: Plane {
                origin: center,
                ..wall.frame
            },
            radius: wall.radius,
        },
        u_range: wall.domain.u,
        axial: v,
        seam,
    };
    let clip = |c, head| {
        if let Some(t) = old_parameter {
            clip_seam(c, v, &section.seam, t, head)
        } else {
            Ok(rebased_seam(c, v, &section.seam, head))
        }
    };
    let part = |above| -> R<CylinderWallFragment> {
        let uses = wall
            .uses
            .iter()
            .map(|c| match (c.slot, above) {
                (WallSlot::LowerRim, false) | (WallSlot::UpperRim, true) => Ok(c.clone()),
                (WallSlot::LowerRim, true) => Ok(section_use(&section, false)),
                (WallSlot::UpperRim, false) => Ok(section_use(&section, true)),
                (WallSlot::SeamHi, _) => clip(c, !above),
                (WallSlot::SeamLo, _) => clip(c, above),
            })
            .collect::<R<Vec<_>>>()?;
        let v = if above {
            ParameterRange {
                min: v,
                max: vr.max,
            }
        } else {
            ParameterRange {
                min: vr.min,
                max: v,
            }
        };
        let fragment = CylinderWallFragment {
            domain: SurfaceDomain {
                u: wall.domain.u,
                v,
            },
            uses,
            ..wall.clone()
        };
        certify_cycle(&fragment)?;
        Ok(fragment)
    };
    Ok(CylinderWallSplit {
        below: part(false)?,
        above: part(true)?,
        section,
    })
}

#[cfg(test)]
#[path = "cylinder_trim_tests.rs"]
mod tests;
