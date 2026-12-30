//! Cut a bounded rectangular parameter region through two coaxial circular
//! sweep faces of a validated solid. The four reveal faces are two planes
//! through the axis and two planes normal to it. This is a local face edit:
//! none of the input's existing faces or edges is reconstructed or renamed.
use super::super::*;
use super::ops::BooleanResultV2;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, Vec3};

#[path = "curved_opening_seam.rs"]
mod seam;
pub(crate) use seam::candidate as seam_candidate;
pub(super) use seam::{sliced_tube, tube_span};

type R<T> = Result<T, BrepV2Error>;
const TAG: &str = "radial-cut/";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "cut_radial_opening",
        reason: reason.into(),
    }
}
fn rng(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn proper(a: ParameterRange) -> bool {
    a.min.is_finite() && a.max.is_finite() && a.min < a.max
}
fn ff(b: bool) -> Orientation {
    if b {
        Orientation::Forward
    } else {
        Orientation::Reversed
    }
}
fn tag(s: &str) -> String {
    format!("{TAG}{s}")
}
fn refs(b: &BrepBodyV2) -> Vec<TopologyRef> {
    let mut ids = vec![TopologyId::Body(b.id.clone())];
    macro_rules! add {
        ($t:ident,$k:ident) => {
            ids.extend(b.$t.iter().map(|x| TopologyId::$k(x.id.clone())));
        };
    }
    add!(shells, Shell);
    add!(faces, Face);
    add!(loops, Loop);
    add!(coedges, Coedge);
    add!(edges, Edge);
    add!(vertices, Vertex);
    ids.into_iter()
        .map(|entity| TopologyRef {
            body: b.id.clone(),
            entity,
        })
        .collect()
}
fn named(b: &BrepBodyV2) -> bool {
    macro_rules! has {
        ($t:ident) => {
            b.$t.iter().any(|x| x.id.0.starts_with(TAG))
        };
    }
    has!(faces) || has!(loops) || has!(coedges) || has!(edges) || has!(vertices)
}
#[derive(Clone, Copy)]
struct Skin {
    f: Plane,
    r: f64,
    d: Vec3,
    u: ParameterRange,
    v: ParameterRange,
}
fn skin(f: &Face) -> R<Skin> {
    let skin = skin_on_chart(f)?;
    if skin.v != UNIT {
        return Err(err("expected a full circular sweep skin on [0,1]"));
    }
    Ok(skin)
}
fn skin_on_chart(f: &Face) -> R<Skin> {
    match &f.surface {
        Surface3D::ExtrudedSurface {
            profile:
                Curve3D::Arc {
                    frame,
                    radius,
                    angles,
                },
            displacement,
        } if f.domain.u == *angles
            && proper(f.domain.v) && f.domain.v.min >= 0. && f.domain.v.max <= 1.
            && f.orientation == Orientation::Forward
            && proper(*angles) =>
        {
            Ok(Skin {
                f: *frame,
                r: *radius,
                d: *displacement,
                u: *angles,
                v: f.domain.v,
            })
        }
        _ => Err(err(
            "expected an outward oriented finite circular sweep skin on [0,1]",
        )),
    }
}
/// Deterministic reduced Taylor series for authored angle tokens within one
/// turn. On |x| <= pi/4 the next series term is < 2e-19; coordinate-scale
/// roundoff is guarded separately. No platform libm values are serialized.
fn sc(a: f64) -> (f64, f64) {
    let q = (a / FRAC_PI_2).round();
    let x = (a - q * FRAC_PI_2) - q * 6.123233995736766e-17;
    let x2 = -x * x;
    let (mut s, mut c) = (x, 1.);
    let (mut st, mut ct) = (x, 1.);
    for i in 1..=9 {
        let k = (2 * i) as f64;
        st *= x2 / (k * (k + 1.));
        ct *= x2 / ((k - 1.) * k);
        s += st;
        c += ct;
    }
    match (q as i32).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}
fn radial(f: Plane, a: f64) -> Vec3 {
    let (s, c) = sc(a);
    f.x_axis * c + f.y_axis * s
}
fn vecscale(p: Vec3) -> f64 {
    p.x.abs().max(p.y.abs()).max(p.z.abs())
}
#[derive(Clone, Copy)]
struct Cut {
    out: Skin,
    inn: Skin,
    a: ParameterRange,
    h: ParameterRange,
    height: f64,
}
// Prove the whole radial interval between the selected boundary patches
// is material. The patches face away from the interval, and no other
// boundary support intersects it. Refuse instead of classifying samples.
fn admit(
    body: &BrepBodyV2,
    outer: &FaceId,
    inner: &FaceId,
    a: ParameterRange,
    h: ParameterRange,
    t: f64,
) -> R<Cut> {
    if named(body)
        || candidate(body)
        || body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || !proper(a)
        || !proper(h)
        || !(a.min >= -TAU && a.max <= TAU && a.max - a.min < PI)
    {
        return Err(err(
            "requires one clean closed solid and a finite aperture narrower than pi",
        ));
    }
    let get = |id: &FaceId| {
        body.faces
            .iter()
            .find(|f| &f.id == id)
            .ok_or_else(|| err("selected face does not exist"))
    };
    let out = skin(get(outer)?)?;
    let inn = skin(get(inner)?)?;
    let z = out.f.normal;
    let height = out.d.dot(z);
    if !(height > t
        && out.d == z * height
        && out.d == inn.d
        && out.f.origin == inn.f.origin
        && out.f.x_axis == inn.f.x_axis
        && out.f.y_axis == -inn.f.y_axis
        && z == -inn.f.normal
        && inn.r > t
        && out.r - inn.r > 4. * t)
    {
        return Err(err("skins must be concentric, normally swept and opposing"));
    }
    let halo = 16. * t;
    if [
        a.min - out.u.min,
        out.u.max - a.max,
        -a.max - inn.u.min,
        inn.u.max + a.min,
        a.max - a.min,
    ]
    .into_iter()
    .any(|x| !(x * inn.r > halo))
        || [h.min, 1. - h.max, h.max - h.min]
            .into_iter()
            .any(|x| !(x * height > halo))
        || (vecscale(out.f.origin) + out.r + height) * 512. * f64::EPSILON >= t
    {
        return Err(err(
            "opening overlaps a seam, an end trim or the tolerance band",
        ));
    }
    let amin = radial(out.f, a.min);
    let amax = radial(out.f, a.max);
    let away = |fr: Plane| -> bool {
        // Dotting the analytic aperture with a plane normal over a strip
        // closed under increasing angle gives extrema at the two ends or
        // at stationary azimuths; use a conservative angular enclosure.
        let mid = (a.min + a.max) * 0.5;
        let m = radial(out.f, mid);
        let projection = fr.normal.dot(m);
        let radius = (a.max - a.min) * 0.5 + 32. * f64::EPSILON;
        let sweep = fr.normal.dot(out.d);
        let origin = fr.normal.dot(out.f.origin - fr.origin);
        let pr = [
            inn.r * (projection - radius),
            inn.r * (projection + radius),
            out.r * (projection - radius),
            out.r * (projection + radius),
        ];
        let lo = origin
            + pr.into_iter().fold(f64::INFINITY, f64::min)
            + (sweep * h.min).min(sweep * h.max);
        let hi = origin
            + pr.into_iter().fold(f64::NEG_INFINITY, f64::max)
            + (sweep * h.min).max(sweep * h.max);
        if lo > halo || hi < -halo {
            return true;
        }
        // For radial boundary planes the projection is exactly a single
        // sinusoid with no possible sign change over length < pi if both
        // endpoints have the same strict sign. |sin| attains its minimum
        // at an end on any such interval.
        let base = fr.normal.dot(out.f.origin - fr.origin);
        if sweep.abs() <= t && base.abs() <= t {
            let p = fr.normal.dot(amin) * inn.r;
            let q = fr.normal.dot(amax) * inn.r;
            return p.min(q) > halo || p.max(q) < -halo;
        }
        false
    };
    for f in &body.faces {
        if &f.id == inner || &f.id == outer {
            continue;
        }
        match &f.surface {
            Surface3D::Plane { frame } if frame.normal == z || frame.normal == -z => {
                let v = (frame.origin - out.f.origin).dot(z);
                if v >= h.min * height - halo && v <= h.max * height + halo {
                    return Err(err("another cap enters the opening height interval"));
                }
            }
            Surface3D::Plane { frame } if away(*frame) => {}
            // Other arc segments can bound a longer annular strip.
            Surface3D::ExtrudedSurface { .. } => {
                let other = skin(f)?;
                if other.f.origin != out.f.origin
                    || other.d != out.d
                    || other.f.x_axis != out.f.x_axis
                    || !(other.f.y_axis == out.f.y_axis || other.f.y_axis == -out.f.y_axis)
                {
                    return Err(err("cannot certify an unrelated curved support clear"));
                }
                if other.r > out.r + halo || other.r < inn.r - halo {
                    continue;
                }
                let s = if other.f.y_axis == out.f.y_axis {
                    1.
                } else {
                    -1.
                };
                let u = [s * other.u.min, s * other.u.max];
                let bounds = rng(u[0].min(u[1]), u[0].max(u[1]));
                if bounds.min.abs() > TAU
                    || bounds.max.abs() > TAU
                    || (-2..=2).any(|n| {
                        let off = n as f64 * TAU;
                        bounds.max + off >= a.min - halo / inn.r
                            && bounds.min + off <= a.max + halo / inn.r
                    })
                {
                    return Err(err("other curved trim overlaps radial interval"));
                }
            }
            _ => {
                return Err(err(
                    "could not prove every other boundary clear of the opening",
                ))
            }
        }
    }
    Ok(Cut {
        out,
        inn,
        a,
        h,
        height,
    })
}
fn corner(k: usize, c: Cut) -> (f64, f64) {
    (
        [c.a.min, c.a.max, c.a.max, c.a.min][k],
        [c.h.min, c.h.min, c.h.max, c.h.max][k],
    )
}
fn point(c: Cut, p: usize) -> Vec3 {
    let (a, h) = corner(p % 4, c);
    let r = if p < 4 { c.out.r } else { c.inn.r };
    c.out.f.origin + radial(c.out.f, a) * r + c.out.d * h
}
fn vertex(p: usize) -> VertexId {
    VertexId(tag(&format!("v{p}")))
}
fn linuv(s: [f64; 2], e: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: s,
        end: e,
        domain: UNIT,
    }
}
fn build(src: &BrepBodyV2, outer: &FaceId, inner: &FaceId, c: Cut) -> R<BrepBodyV2> {
    let mut b = src.clone();
    let mut edge_map = BTreeMap::<(usize, usize), (EdgeId, usize, usize)>::new();
    for p in 0..8 {
        b.vertices.push(Vertex {
            id: vertex(p),
            position: point(c, p),
        });
    }
    for (i, j) in [
        (0, 1),
        (3, 2),
        (0, 3),
        (1, 2),
        (4, 5),
        (7, 6),
        (4, 7),
        (5, 6),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ] {
        let id = EdgeId(tag(&format!("e{i}-{j}")));
        let (curve, domain) = if (i % 4 == 0 && j == i + 1) || (i % 4 == 3 && j + 1 == i) {
            let (_, h) = corner(i % 4, c);
            (
                Curve3D::Arc {
                    frame: Plane {
                        origin: c.out.f.origin + c.out.d * h,
                        ..c.out.f
                    },
                    radius: if i < 4 { c.out.r } else { c.inn.r },
                    angles: c.a,
                },
                c.a,
            )
        } else {
            (
                Curve3D::Line {
                    start: point(c, i),
                    end: point(c, j),
                },
                UNIT,
            )
        };
        b.edges.push(Edge {
            id: id.clone(),
            start: vertex(i),
            end: vertex(j),
            curve,
            domain,
        });
        edge_map.insert((i.min(j), i.max(j)), (id, i, j));
    }
    let mut twins = BTreeMap::<EdgeId, usize>::new();
    let mut ring = |b: &mut BrepBodyV2,
                    name: &str,
                    ps: [usize; 4],
                    chart: &dyn Fn(usize, usize) -> PCurve2D|
     -> R<LoopId> {
        let lid = LoopId(tag(name));
        let mut cs = vec![];
        for j in 0..4 {
            let p = ps[j];
            let q = ps[(j + 1) % 4];
            let (eid, s, _) = edge_map
                .get(&(p.min(q), p.max(q)))
                .ok_or_else(|| err("unmatched analytic rail"))?;
            let cid = CoedgeId(format!("{}/{j}", lid.0));
            let orientation = ff(*s == p);
            let idx = b.coedges.len();
            let mut twin = None;
            if let Some(peer) = twins.remove(eid) {
                if b.coedges[peer].orientation == orientation {
                    return Err(err("inconsistent oriented edge use"));
                }
                twin = Some(b.coedges[peer].id.clone());
                b.coedges[peer].twin = Some(cid.clone());
            } else {
                twins.insert(eid.clone(), idx);
            }
            b.coedges.push(Coedge {
                id: cid.clone(),
                edge: eid.clone(),
                orientation,
                twin,
                pcurve: chart(p, q),
            });
            cs.push(cid);
        }
        b.loops.push(Loop {
            id: lid.clone(),
            coedges: cs,
        });
        Ok(lid)
    };
    for (i, id) in [outer, inner].into_iter().enumerate() {
        let s = if i == 0 { 1. } else { -1. };
        let uv = |p: usize| {
            let (a, v) = corner(p % 4, c);
            [s * a, v]
        };
        let lid = ring(
            &mut b,
            if i == 0 { "outer" } else { "inner" },
            if i == 0 { [0, 3, 2, 1] } else { [4, 5, 6, 7] },
            &|p, q| linuv(uv(p), uv(q)),
        )?;
        b.faces
            .iter_mut()
            .find(|f| f.id == *id)
            .ok_or_else(|| err("missing skin"))?
            .inner_loops
            .push(lid);
    }
    for k in 0..4 {
        let ps = [k, (k + 1) % 4, (k + 1) % 4 + 4, k + 4];
        let horizontal = k % 2 == 0;
        let (a, h) = corner(k, c);
        let axis = radial(c.out.f, a);
        let frame = if horizontal {
            Plane {
                origin: c.out.f.origin + c.out.d * h,
                ..c.out.f
            }
        } else {
            Plane {
                origin: c.out.f.origin,
                x_axis: axis,
                y_axis: c.out.f.normal,
                normal: axis.cross(c.out.f.normal),
            }
        };
        RigidPlacement::try_from(frame)?;
        let uv = |p: usize| {
            let (u, v) = corner(p % 4, c);
            let r = if p < 4 { c.out.r } else { c.inn.r };
            if horizontal {
                let (s, co) = sc(u);
                [r * co, r * s]
            } else {
                [r, c.height * v]
            }
        };
        let lid = ring(&mut b, &format!("reveal-ring{k}"), ps, &|p, q| {
            if horizontal && p / 4 == q / 4 {
                PCurve2D::Arc {
                    center: [0., 0.],
                    radius: if p < 4 { c.out.r } else { c.inn.r },
                    angles: c.a,
                    reversed: corner(p % 4, c).0 > corner(q % 4, c).0,
                }
            } else {
                linuv(uv(p), uv(q))
            }
        })?;
        let id = FaceId(tag(&format!("reveal{k}")));
        b.shells[0].faces.push(id.clone());
        // Derive the local chart box from the newly created rim itself. This
        // is intrinsic to the bounded analytic face and survives STEP reopen.
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for pc in b.coedges.iter().rev().take(4).map(|e| &e.pcurve) {
            let segment = match pc {
                PCurve2D::Line { start, end, .. } => sweep_extrude::ProfileSegment::Line {
                    start: *start,
                    end: *end,
                },
                PCurve2D::Arc {
                    center,
                    radius,
                    angles,
                    ..
                } => sweep_extrude::ProfileSegment::Arc {
                    center: *center,
                    radius: *radius,
                    start_angle: angles.min,
                    sweep_angle: angles.max - angles.min,
                },
                _ => return Err(err("unsupported reveal trim")),
            };
            let (l, h) = segment.bounds();
            for i in 0..2 {
                lo[i] = lo[i].min(l[i]);
                hi[i] = hi[i].max(h[i]);
            }
        }
        let domain = SurfaceDomain {
            u: rng(lo[0], hi[0]),
            v: rng(lo[1], hi[1]),
        };
        b.faces.push(Face {
            id,
            surface: Surface3D::Plane { frame },
            domain,
            orientation: ff(k < 2),
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
    }
    if !twins.is_empty() {
        return Err(err("free edge after opening"));
    }
    Ok(b)
}
/// Both ranges are in the outer face chart: radians and normalized sweep
/// height respectively. Returns exactly one closed solid retaining its ID.
pub fn cut_radial_opening(
    src: &BrepBodyV2,
    outer: &FaceId,
    inner: &FaceId,
    angle: ParameterRange,
    height: ParameterRange,
    tolerance: f64,
) -> R<BooleanResultV2> {
    validate::validate(src, tolerance)?;
    if seam::requested(src, angle) {
        return seam::opening(src, outer, inner, angle, height, tolerance);
    }
    let c = admit(src, outer, inner, angle, height, tolerance)?;
    let b = build(src, outer, inner, c)?;
    validate::validate(&b, tolerance)?;
    let orig = refs(src);
    let seen: BTreeSet<_> = orig.iter().map(|r| r.entity.clone()).collect();
    let evolution = TopologyEvolution {
        preserved: orig
            .into_iter()
            .map(|r| PreservedTopology {
                from: r.clone(),
                to: r,
            })
            .collect(),
        created: refs(&b)
            .into_iter()
            .filter(|r| !seen.contains(&r.entity))
            .collect(),
        ..Default::default()
    };
    Ok(BooleanResultV2 {
        bodies: vec![b],
        evolution,
    })
}
pub(crate) fn candidate(b: &BrepBodyV2) -> bool {
    seam::candidate(b)
        || b.faces.iter().any(|f| {
            !f.inner_loops.is_empty()
                && matches!(
                    f.surface,
                    Surface3D::ExtrudedSurface {
                        profile: Curve3D::Arc { .. },
                        ..
                    }
                )
        })
}
// A persisted topology ID is an opaque handle, not a semantic tag. Walk from
// both swept skins through their actual twins to identify the local cut.
struct Aperture<'a> {
    outer: &'a Face,
    inner: &'a Face,
    faces: BTreeSet<FaceId>,
    loops: BTreeSet<LoopId>,
    coedges: BTreeSet<CoedgeId>,
    edges: BTreeSet<EdgeId>,
    vertices: BTreeSet<VertexId>,
}
fn aperture(b: &BrepBodyV2) -> R<Aperture<'_>> {
    let sides: Vec<_> = b
        .faces
        .iter()
        .filter(|f| {
            !f.inner_loops.is_empty()
                && matches!(
                    f.surface,
                    Surface3D::ExtrudedSurface {
                        profile: Curve3D::Arc { .. },
                        ..
                    }
                )
        })
        .collect();
    let [a, z] = sides.as_slice() else {
        return Err(err("expected two trimmed circular skins"));
    };
    let (outer, inner) = if skin(a)?.r > skin(z)?.r {
        (*a, *z)
    } else {
        (*z, *a)
    };
    let mut p = Aperture {
        outer,
        inner,
        faces: BTreeSet::new(),
        loops: BTreeSet::new(),
        coedges: BTreeSet::new(),
        edges: BTreeSet::new(),
        vertices: BTreeSet::new(),
    };
    let rings: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let uses: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut incidence = BTreeMap::new();
    for f in &b.faces {
        if let Some(lid) = &f.outer_loop {
            let l = rings.get(lid).ok_or_else(|| err("missing face boundary"))?;
            for id in &l.coedges {
                if incidence.insert(id, (f, l.id.clone())).is_some() {
                    return Err(err("ambiguous coedge owner"));
                }
            }
        }
    }
    for f in [outer, inner] {
        let [id] = f.inner_loops.as_slice() else {
            return Err(err("only one aperture per skin is certified"));
        };
        let l = rings.get(id).ok_or_else(|| err("missing skin trim"))?;
        if l.coedges.len() != 4 || !p.loops.insert(id.clone()) {
            return Err(err("expected distinct quadrangular trim loops"));
        }
        let mut adjacent = BTreeSet::new();
        for cid in &l.coedges {
            let peer = uses
                .get(cid)
                .and_then(|c| c.twin.as_ref())
                .and_then(|t| incidence.get(t))
                .ok_or_else(|| err("trim twin must belong to a reveal outer loop"))?;
            if !peer.0.inner_loops.is_empty()
                || !matches!(peer.0.surface, Surface3D::Plane { .. })
                || !adjacent.insert(peer.0.id.clone())
            {
                return Err(err("trim does not border four distinct planar reveals"));
            }
            p.loops.insert(peer.1.clone());
        }
        if f.id == outer.id {
            p.faces = adjacent;
        } else if adjacent != p.faces {
            return Err(err("the two trims do not share the same four reveal faces"));
        }
    }
    for id in &p.loops {
        let l = rings.get(id).ok_or_else(|| err("missing aperture loop"))?;
        if l.coedges.len() != 4 {
            return Err(err("nonquadrangular reveal loop"));
        }
        for id in &l.coedges {
            let c = uses.get(id).ok_or_else(|| err("missing aperture coedge"))?;
            p.coedges.insert(id.clone());
            p.edges.insert(c.edge.clone());
        }
    }
    for e in b.edges.iter().filter(|e| p.edges.contains(&e.id)) {
        p.vertices.insert(e.start.clone());
        p.vertices.insert(e.end.clone());
    }
    if (
        p.faces.len(),
        p.loops.len(),
        p.coedges.len(),
        p.edges.len(),
        p.vertices.len(),
    ) != (4, 6, 24, 12, 8)
    {
        return Err(err("aperture has invalid incidence counts"));
    }
    Ok(p)
}
// Map only the newly cut patch to the IDs of the independent reconstruction.
// Each match is unique and exact. A one-ULP displacement is not a match.
fn canonical_patch(b: &BrepBodyV2, p: &Aperture<'_>, expected: &BrepBodyV2) -> R<BrepBodyV2> {
    fn unique<'a, I: Ord + Clone>(mut rows: impl Iterator<Item = &'a I>) -> R<I>
    where
        I: 'a,
    {
        let first = rows
            .next()
            .ok_or_else(|| err("no matching reconstructed incidence"))?;
        if rows.next().is_some() {
            return Err(err("ambiguous reconstructed incidence"));
        }
        Ok(first.clone())
    }
    let q = aperture(expected)?;
    let mut verts = BTreeMap::new();
    let mut edges = BTreeMap::new();
    let mut coedges = BTreeMap::new();
    let mut loops = BTreeMap::new();
    let mut faces = BTreeMap::new();
    for v in b.vertices.iter().filter(|v| p.vertices.contains(&v.id)) {
        let id = unique(
            expected
                .vertices
                .iter()
                .filter(|x| q.vertices.contains(&x.id) && x.position == v.position)
                .map(|x| &x.id),
        )?;
        verts.insert(v.id.clone(), id);
    }
    for e in b.edges.iter().filter(|e| p.edges.contains(&e.id)) {
        let id = unique(
            expected
                .edges
                .iter()
                .filter(|x| {
                    q.edges.contains(&x.id)
                        && Some(&x.start) == verts.get(&e.start)
                        && Some(&x.end) == verts.get(&e.end)
                })
                .map(|x| &x.id),
        )?;
        edges.insert(e.id.clone(), id);
    }
    for c in b.coedges.iter().filter(|c| p.coedges.contains(&c.id)) {
        let id = unique(
            expected
                .coedges
                .iter()
                .filter(|x| {
                    q.coedges.contains(&x.id)
                        && Some(&x.edge) == edges.get(&c.edge)
                        && x.orientation == c.orientation
                })
                .map(|x| &x.id),
        )?;
        coedges.insert(c.id.clone(), id);
    }
    for l in b.loops.iter().filter(|l| p.loops.contains(&l.id)) {
        let id = unique(
            expected
                .loops
                .iter()
                .filter(|x| {
                    q.loops.contains(&x.id)
                        && x.coedges
                            .iter()
                            .map(Some)
                            .eq(l.coedges.iter().map(|c| coedges.get(c)))
                })
                .map(|x| &x.id),
        )?;
        loops.insert(l.id.clone(), id);
    }
    for f in b.faces.iter().filter(|f| p.faces.contains(&f.id)) {
        let id = unique(
            expected
                .faces
                .iter()
                .filter(|x| {
                    q.faces.contains(&x.id)
                        && x.outer_loop.as_ref() == f.outer_loop.as_ref().and_then(|l| loops.get(l))
                })
                .map(|x| &x.id),
        )?;
        faces.insert(f.id.clone(), id);
    }
    fn map<I: Ord + Clone>(id: &mut I, m: &BTreeMap<I, I>) {
        if let Some(r) = m.get(id) {
            *id = r.clone();
        }
    }
    let mut actual = b.clone();
    for s in &mut actual.shells {
        for f in &mut s.faces {
            map(f, &faces);
        }
    }
    for f in &mut actual.faces {
        map(&mut f.id, &faces);
        for l in f.outer_loop.iter_mut().chain(f.inner_loops.iter_mut()) {
            map(l, &loops);
        }
    }
    for l in &mut actual.loops {
        map(&mut l.id, &loops);
        for c in &mut l.coedges {
            map(c, &coedges);
        }
    }
    for c in &mut actual.coedges {
        map(&mut c.id, &coedges);
        map(&mut c.edge, &edges);
        if let Some(t) = &mut c.twin {
            map(t, &coedges);
        }
    }
    for e in &mut actual.edges {
        map(&mut e.id, &edges);
        map(&mut e.start, &verts);
        map(&mut e.end, &verts);
    }
    for v in &mut actual.vertices {
        map(&mut v.id, &verts);
    }
    Ok(actual)
}
fn restore(b: &BrepBodyV2, t: f64) -> R<(BrepBodyV2, Cut)> {
    if seam::candidate(b) {
        return seam::restore(b, t);
    }
    if b.shells.len() != 1 {
        return Err(err("expected a single connected shell"));
    }
    let patch = aperture(b)?;
    let (outer, inner) = (patch.outer, patch.inner);
    let l = b
        .loops
        .iter()
        .find(|l| outer.inner_loops.contains(&l.id))
        .ok_or_else(|| err("missing outer trim"))?;
    if l.coedges.len() != 4 {
        return Err(err("radial window UV is not a rectangle"));
    }
    let mut us = Vec::new();
    let mut vs = Vec::new();
    for id in &l.coedges {
        let co = b
            .coedges
            .iter()
            .find(|co| co.id == *id)
            .ok_or_else(|| err("missing outer UV coedge"))?;
        let PCurve2D::Line { start, .. } = co.pcurve else {
            return Err(err("curvilinear window UV not certified"));
        };
        if !start[0].is_finite() || !start[1].is_finite() {
            return Err(err("nonfinite radial UV"));
        }
        us.push(start[0]);
        vs.push(start[1]);
    }
    let bounds = |v: &[f64]| {
        rng(
            v.iter().copied().fold(f64::INFINITY, f64::min),
            v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let mut src = b.clone();
    macro_rules! strip {
        ($t:ident) => {
            src.$t.retain(|x| !patch.$t.contains(&x.id))
        };
    }
    strip!(faces);
    strip!(loops);
    strip!(coedges);
    strip!(edges);
    strip!(vertices);
    src.shells[0].faces.retain(|id| !patch.faces.contains(id));
    for f in &mut src.faces {
        f.inner_loops.retain(|l| !patch.loops.contains(l));
    }
    if candidate(&src) {
        return Err(err("unresolved prior nonplanar trims"));
    }
    validate::validate(&src, t)?;
    let c = admit(&src, &outer.id, &inner.id, bounds(&us), bounds(&vs), t)?;
    let mut expected = build(&src, &outer.id, &inner.id, c)?;
    let mut actual = canonical_patch(b, &patch, &expected)?;
    // Table order is not a persistent identifier.
    for v in [&mut expected, &mut actual] {
        v.shells[0].faces.sort();
        macro_rules! sort {
            ($t:ident) => {
                v.$t.sort_by(|a, b| a.id.cmp(&b.id))
            };
        }
        sort!(faces);
        sort!(loops);
        sort!(coedges);
        sort!(edges);
        sort!(vertices);
    }
    if actual != expected {
        return Err(err(
            "persisted radial cut does not reproduce the exact closed analytic topology",
        ));
    }
    Ok((src, c))
}
/// Called after the shared topology/link checks and master edge checks.
pub(crate) fn certify(b: &BrepBodyV2, t: f64) -> R<()> {
    restore(b, t).map(|_| ())
}
/// Closed-form radial-sector subtraction, in the rotation-only frame used
/// internally by the mass-property integrator. No coarse mesh is measured.
pub(crate) fn relative_mass(
    b: &BrepBodyV2,
    t: f64,
    base: impl FnOnce(&BrepBodyV2, f64) -> R<measure::MassProperties>,
) -> R<measure::MassProperties> {
    let (src, c) = restore(b, t)?;
    let mut m = base(&src, t)?;
    let ro = c.out.r;
    let ri = c.inn.r;
    let dr = ro - ri;
    let du = c.a.max - c.a.min;
    let dz = (c.h.max - c.h.min) * c.height;
    let area = 0.5 * dr * (ro + ri) * du;
    let dv = area * dz;
    let volume = m.volume - dv;
    if !(volume > t * t * t
        && dv > 0.
        && dv.is_finite()
        && volume.is_finite()
        && volume > 512. * f64::EPSILON * m.volume)
    {
        return Err(err("volume subtraction loses precision"));
    }
    let r_bar = (2. / 3.) * (ro * ro + ri * ro + ri * ri) / (ro + ri);
    let half = du * 0.5;
    let mean_r = r_bar * sc(half).0 / half;
    let ctr = c.out.f.origin
        + radial(c.out.f, (c.a.max + c.a.min) * 0.5) * mean_r
        + c.out.d * ((c.h.max + c.h.min) * 0.5);
    let v = b.placement.world_vector(ctr)?;
    m.centroid = m.centroid + (m.centroid - v) * (dv / volume);
    m.area += 2. * (area + dr * dz) - (ro + ri) * du * dz;
    m.volume = volume;
    if !(m.area.is_finite() && m.area > 0. && vecscale(m.centroid).is_finite()) {
        return Err(err("nonfinite radial-cut mass properties"));
    }
    // Cut interval is separated from both end caps: every radial extremum
    // removed from a wall interior survives on its parallel end caps.
    Ok(m)
}
/// Certified Cartesian cells of the skin's UV domain outside its aperture.
/// The input has already passed analytic validation. Only these four strips
/// are sent to the existing chord-tolerance arc renderer.
pub(crate) fn display_cells(b: &BrepBodyV2, f: &Face) -> R<Vec<SurfaceDomain>> {
    if seam::candidate(b) {
        return seam::cells(b, f);
    }
    let [id] = f.inner_loops.as_slice() else {
        return Err(err("expected a single certified UV aperture"));
    };
    let l = b
        .loops
        .iter()
        .find(|l| &l.id == id)
        .ok_or_else(|| err("missing display trim"))?;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for id in &l.coedges {
        let c = b
            .coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| err("missing display coedge"))?;
        let PCurve2D::Line { start, .. } = c.pcurve else {
            return Err(err("nonrectangular display trim"));
        };
        for j in 0..2 {
            lo[j] = lo[j].min(start[j]);
            hi[j] = hi[j].max(start[j]);
        }
    }
    let u = f.domain.u;
    let v = f.domain.v;
    // Non-overlapping strips; all strips reference the original FaceId.
    Ok(vec![
        SurfaceDomain {
            u: rng(u.min, lo[0]),
            v,
        },
        SurfaceDomain {
            u: rng(hi[0], u.max),
            v,
        },
        SurfaceDomain {
            u: rng(lo[0], hi[0]),
            v: rng(v.min, lo[1]),
        },
        SurfaceDomain {
            u: rng(lo[0], hi[0]),
            v: rng(hi[1], v.max),
        },
    ])
}
#[cfg(test)]
#[path = "curved_opening_tests.rs"]
mod tests;
