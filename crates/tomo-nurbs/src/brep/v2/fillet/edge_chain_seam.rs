//! Exact mixed-chain surgery. The witness ties all supports to actual source
//! owners and picked curve masters before any trim is authored.
use super::{lineage, unsupported, ResultV2, UNIT};
use crate::brep::v2::{edit::EditedBody, validate, *};
use std::{collections::BTreeMap, f64::consts::FRAC_PI_2 as Q};
use tomo_geom::{Plane, Vec3};
const ANGLE: ParameterRange = ParameterRange { min: 0., max: Q };
type Uv = [f64; 2];

fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let r = a + b;
    let q = r - a;
    (r.is_finite() && (a - (r - q)) + (b - q) == 0.).then_some(r)
}
fn add(a: Vec3, b: Vec3) -> Option<Vec3> {
    Some(Vec3::new(
        exact_sum(a.x, b.x)?,
        exact_sum(a.y, b.y)?,
        exact_sum(a.z, b.z)?,
    ))
}
fn axis(a: Vec3) -> bool {
    let v = [a.x.abs(), a.y.abs(), a.z.abs()];
    v.iter().filter(|&&x| x == 1.).count() == 1 && v.iter().all(|&x| x == 0. || x == 1.)
}
fn chart(o: Vec3, x: Vec3, y: Vec3) -> Plane {
    Plane {
        origin: o,
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    }
}
fn chart_ok(p: Plane) -> bool {
    axis(p.x_axis) && axis(p.y_axis) && axis(p.normal) && p.x_axis.cross(p.y_axis) == p.normal
}
fn quadrant(t: f64) -> Option<usize> {
    (-8_i32..=8)
        .find(|&i| f64::from(i) * Q == t)
        .map(|i| i.rem_euclid(4) as usize)
}
fn dir(p: Plane, a: f64) -> Option<Vec3> {
    Some([p.x_axis, p.y_axis, -p.x_axis, -p.y_axis][quadrant(a)?])
}
fn point(face: Plane, uv: Uv) -> Option<Vec3> {
    add(add(face.origin, face.x_axis * uv[0])?, face.y_axis * uv[1])
}
fn project(p: Plane, v: Vec3) -> Option<Uv> {
    let d = add(v, -p.origin)?;
    let uv = [d.dot(p.x_axis), d.dot(p.y_axis)];
    (point(p, uv)? == v).then_some(uv)
}
fn pc_line(start: Uv, end: Uv) -> PCurve2D {
    PCurve2D::Line {
        start,
        end,
        domain: UNIT,
    }
}
fn pr(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn arc(frame: Plane, radius: f64) -> Curve3D {
    Curve3D::Arc {
        frame,
        radius,
        angles: ANGLE,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Trace {
    Line(Vec3, Vec3),
    Arc {
        center: Vec3,
        from: Vec3,
        to: Vec3,
        radius: f64,
    },
}
impl Trace {
    fn flip(self) -> Self {
        match self {
            Self::Line(a, b) => Self::Line(b, a),
            Self::Arc {
                center,
                from,
                to,
                radius,
            } => Self::Arc {
                center,
                from: to,
                to: from,
                radius,
            },
        }
    }
    fn ends(self) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Line(a, b) => Some((a, b)),
            Self::Arc {
                center,
                from,
                to,
                radius,
            } => Some((add(center, from * radius)?, add(center, to * radius)?)),
        }
    }
}
fn curve_arc(fr: Plane, r: f64, a: f64, b: f64) -> Option<Trace> {
    if !chart_ok(fr) || ((a - b).abs() != Q) || !r.is_finite() || r <= 0. {
        return None;
    }
    Some(Trace::Arc {
        center: fr.origin,
        from: dir(fr, a)?,
        to: dir(fr, b)?,
        radius: r,
    })
}
fn trace(e: &Edge) -> Option<Trace> {
    match e.curve {
        Curve3D::Line { start, end } if e.domain == UNIT && start != end => {
            Some(Trace::Line(start, end))
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } if angles == e.domain && angles.max > angles.min => {
            curve_arc(frame, radius, angles.min, angles.max)
        }
        _ => None,
    }
}
#[cfg(test)]
fn flipped(o: Orientation) -> Orientation {
    if o == Orientation::Forward {
        Orientation::Reversed
    } else {
        Orientation::Forward
    }
}
fn directed(e: &Edge, o: Orientation) -> Option<Trace> {
    let x = trace(e)?;
    Some(if o == Orientation::Forward {
        x
    } else {
        x.flip()
    })
}
fn plane_use(p: Plane, trim: Trace) -> Option<PCurve2D> {
    Some(match trim {
        Trace::Line(a, b) => pc_line(project(p, a)?, project(p, b)?),
        Trace::Arc {
            center,
            from,
            to,
            radius,
        } => {
            let dirs = [p.x_axis, p.y_axis, -p.x_axis, -p.y_axis];
            let a = dirs.iter().position(|&d| d == from)?;
            let b = dirs.iter().position(|&d| d == to)?;
            let (i, reversed) = if (a + 1) % 4 == b {
                (a, false)
            } else if (b + 1) % 4 == a {
                (b, true)
            } else {
                return None;
            };
            PCurve2D::Arc {
                center: project(p, center)?,
                radius,
                angles: pr(i as f64 * Q, (i + 1) as f64 * Q),
                reversed,
            }
        }
    })
}
fn lifts(p: Plane, uv: &PCurve2D) -> Option<Trace> {
    match *uv {
        PCurve2D::Line { start, end, domain } if domain == UNIT => {
            Some(Trace::Line(point(p, start)?, point(p, end)?))
        }
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } if angles.max > angles.min => {
            let b = curve_arc(
                chart(point(p, center)?, p.x_axis, p.y_axis),
                radius,
                angles.min,
                angles.max,
            )?;
            Some(if reversed { b.flip() } else { b })
        }
        _ => None,
    }
}

// All incidence tables are actual references into one structurally validated
// shell. A pick that merely overlaps the visible rail is never equivalent.
struct Source<'a> {
    b: &'a BrepBodyV2,
    rings: BTreeMap<&'a FaceId, &'a Loop>,
    uses: BTreeMap<&'a CoedgeId, &'a Coedge>,
    vertices: BTreeMap<&'a VertexId, Vec3>,
}
impl<'a> Source<'a> {
    fn index(b: &'a BrepBodyV2) -> Option<Self> {
        if !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
            || (
                b.faces.len(),
                b.loops.len(),
                b.edges.len(),
                b.coedges.len(),
                b.vertices.len(),
            ) != (6, 6, 12, 24, 8)
            || b.faces.iter().any(|f| !f.inner_loops.is_empty())
        {
            return None;
        }
        let by_loop = b
            .loops
            .iter()
            .map(|l| (&l.id, l))
            .collect::<BTreeMap<_, _>>();
        let rings = b
            .faces
            .iter()
            .map(|f| Some((&f.id, *by_loop.get(f.outer_loop.as_ref()?)?)))
            .collect::<Option<BTreeMap<_, _>>>()?;
        if rings.values().any(|l| l.coedges.len() != 4) {
            return None;
        }
        Some(Self {
            b,
            rings,
            uses: b.coedges.iter().map(|c| (&c.id, c)).collect(),
            vertices: b.vertices.iter().map(|v| (&v.id, v.position)).collect(),
        })
    }
    fn ring(&self, f: &Face) -> Option<&'a Loop> {
        self.rings.get(&f.id).copied()
    }
    fn use_at(&self, f: &Face, e: &EdgeId) -> Option<&'a Coedge> {
        self.ring(f)?
            .coedges
            .iter()
            .filter_map(|i| self.uses.get(i).copied())
            .find(|c| c.edge == *e)
    }
    fn owns(&self, f: &Face, edges: &[&Edge]) -> bool {
        edges.iter().all(|e| self.use_at(f, &e.id).is_some())
    }
    fn edge(&self, id: &EdgeId) -> Option<&'a Edge> {
        self.b.edges.iter().find(|e| e.id == *id)
    }
    fn vertex(&self, p: Vec3) -> Option<&'a VertexId> {
        let mut found = self
            .vertices
            .iter()
            .filter(|(_, v)| **v == p)
            .map(|(k, _)| *k);
        let v = found.next()?;
        found.next().is_none().then_some(v)
    }
    fn master(&self, expect: Trace) -> Option<&'a Edge> {
        let mut found = self.b.edges.iter().filter(|e| {
            let Some(raw) = trace(e) else {
                return false;
            };
            let Some((a, b)) = raw.ends() else {
                return false;
            };
            if self.vertices.get(&e.start) != Some(&a) || self.vertices.get(&e.end) != Some(&b) {
                return false;
            }
            raw == expect || raw.flip() == expect
        });
        let e = found.next()?;
        found.next().is_none().then_some(e)
    }
    fn plane(&self, n: Vec3, at: Vec3, es: [&Edge; 4]) -> Option<&'a Face> {
        let mut candidates = self.b.faces.iter().filter(|f| match f.surface {
            Surface3D::Plane { frame } => {
                chart_ok(frame)
                    && outward(f, frame) == n
                    && add(at, -frame.origin).is_some_and(|d| d.dot(n) == 0.)
                    && self.owns(f, &es)
            }
            _ => false,
        });
        let f = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        let Surface3D::Plane { frame } = f.surface else {
            return None;
        };
        for e in es {
            let c = self.use_at(f, &e.id)?;
            if lifts(frame, &c.pcurve)? != directed(e, c.orientation)? {
                return None;
            }
        }
        Some(f)
    }
}
fn outward(f: &Face, fr: Plane) -> Vec3 {
    if f.orientation == Orientation::Forward {
        fr.normal
    } else {
        -fr.normal
    }
}
fn four<'a>(s: &Source<'a>, pts: [Vec3; 4], bend: Trace) -> Option<[&'a Edge; 4]> {
    Some([
        s.master(Trace::Line(pts[0], pts[1]))?,
        s.master(bend)?,
        s.master(Trace::Line(pts[2], pts[3]))?,
        s.master(Trace::Line(pts[3], pts[0]))?,
    ])
}

struct Witness<'a> {
    top: [&'a Edge; 4],
    base: [&'a Edge; 4],
    rails: [&'a Edge; 4],
    base_face: &'a Face,
    left: &'a Face,
    straight: &'a Face,
    end: &'a Face,
    curved: &'a Face,
    foot: Vec3,
    q: Vec3,
    x: Vec3,
    k: Vec3,
    l: f64,
    r: f64,
    h: f64,
}
fn source_witness<'a>(
    s: &Source<'a>,
    a: &EdgeId,
    b: &EdgeId,
    r: f64,
    t: f64,
) -> Option<Witness<'a>> {
    let (e, f) = (s.edge(a)?, s.edge(b)?);
    let (line, turn) = match (trace(e)?, trace(f)?) {
        (Trace::Line(..), Trace::Arc { .. }) => (e, f),
        (Trace::Arc { .. }, Trace::Line(..)) => (f, e),
        _ => return None,
    };
    let shared = [&line.start, &line.end]
        .into_iter()
        .filter(|id| **id == turn.start || **id == turn.end)
        .collect::<Vec<_>>();
    let [station] = shared.as_slice() else {
        return None;
    };
    let j = *s.vertices.get(*station)?;
    let Trace::Arc {
        center,
        from,
        to,
        radius,
    } = trace(turn)?
    else {
        return None;
    };
    if radius != r {
        return None;
    }
    let q = if add(center, from * r)? == j {
        from
    } else if add(center, to * r)? == j {
        to
    } else {
        return None;
    };
    let mut caps = s.b.faces.iter().filter(|f| s.owns(f, &[line, turn]));
    let fc = caps.next()?;
    if caps.next().is_some() {
        return None;
    }
    let Surface3D::Plane { frame } = fc.surface else {
        return None;
    };
    let k = outward(fc, frame);
    let x = k.cross(q);
    if !chart_ok(frame) || !axis(q) || !axis(x) || q.cross(x) != k {
        return None;
    }
    let end_id = if &line.start == *station {
        &line.end
    } else {
        &line.start
    };
    let a_top = *s.vertices.get(end_id)?;
    let l = add(j, -a_top)?.dot(x);
    if !l.is_finite() || l <= t || add(j, -x * l)? != a_top {
        return None;
    }
    let c_top = add(center, x * r)?;
    let d_top = add(center, -x * l)?;
    let top_pts = [a_top, j, c_top, d_top];
    let top = four(
        s,
        top_pts,
        Trace::Arc {
            center,
            from: q,
            to: x,
            radius: r,
        },
    )?;
    if top[0].id != line.id || top[1].id != turn.id || s.plane(k, center, top)?.id != fc.id {
        return None;
    }
    let mut low = s.b.faces.iter().filter_map(|g| match g.surface {
        Surface3D::Plane { frame } if chart_ok(frame) && outward(g, frame) == -k => Some(g),
        _ => None,
    });
    let lower = low.next()?;
    if low.next().is_some() {
        return None;
    }
    let Surface3D::Plane { frame: bf } = lower.surface else {
        return None;
    };
    let h = add(center, -bf.origin)?.dot(k);
    if h <= r || exact_sum(h, -r)? <= t {
        return None;
    }
    let foot = add(center, -k * h)?;
    let base_pts = [
        add(a_top, -k * h)?,
        add(j, -k * h)?,
        add(c_top, -k * h)?,
        add(d_top, -k * h)?,
    ];
    let base = four(
        s,
        base_pts,
        Trace::Arc {
            center: foot,
            from: q,
            to: x,
            radius: r,
        },
    )?;
    let rails = [
        s.master(Trace::Line(base_pts[0], top_pts[0]))?,
        s.master(Trace::Line(base_pts[1], top_pts[1]))?,
        s.master(Trace::Line(base_pts[2], top_pts[2]))?,
        s.master(Trace::Line(base_pts[3], top_pts[3]))?,
    ];
    let base_face = s.plane(-k, foot, base)?;
    if base_face.id != lower.id {
        return None;
    }
    let left = s.plane(-x, base_pts[0], [base[3], rails[0], top[3], rails[3]])?;
    let straight = s.plane(q, base_pts[0], [base[0], rails[1], top[0], rails[0]])?;
    let end = s.plane(-q, base_pts[3], [base[2], rails[2], top[2], rails[3]])?;
    let mut bends =
        s.b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }));
    let curved = bends.next()?;
    if bends.next().is_some()
        || curved.orientation != Orientation::Forward
        || !s.owns(curved, &[base[1], top[1], rails[1], rails[2]])
    {
        return None;
    }
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc {
            frame,
            radius,
            angles,
        },
        displacement,
    } = curved.surface
    else {
        return None;
    };
    if radius != r
        || displacement != k * h
        || curved.domain.u != angles
        || curved.domain.v != UNIT
        || curve_arc(frame, r, angles.min, angles.max)?
            != (Trace::Arc {
                center: foot,
                from: q,
                to: x,
                radius: r,
            })
    {
        return None;
    }
    for ed in [base[1], top[1], rails[1], rails[2]] {
        let c = s.use_at(curved, &ed.id)?;
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return None;
        };
        if domain != UNIT
            || ![0., 1.].contains(&start[1])
            || ![0., 1.].contains(&end[1])
            || ![angles.min, angles.max].contains(&start[0])
            || ![angles.min, angles.max].contains(&end[0])
        {
            return None;
        }
        let lift = |v: Uv| add(add(foot, displacement * v[1])?, dir(frame, v[0])? * r);
        let t = if start[0] == end[0] {
            Trace::Line(lift(start)?, lift(end)?)
        } else if start[1] == end[1] {
            curve_arc(
                chart(
                    add(foot, displacement * start[1])?,
                    frame.x_axis,
                    frame.y_axis,
                ),
                r,
                start[0],
                end[0],
            )?
        } else {
            return None;
        };
        if t != directed(ed, c.orientation)? {
            return None;
        }
    }
    Some(Witness {
        top,
        base,
        rails,
        base_face,
        left,
        straight,
        end,
        curved,
        foot,
        q,
        x,
        k,
        l,
        r,
        h,
    })
}

struct FacePatch<'a> {
    // The inherited row is the actual old owner, never a guessed owner by ID.
    old: Option<&'a Face>,
    face: Face,
    uses: Vec<(usize, Orientation, PCurve2D)>,
}

// Generic two-owner sewing for replaced outer rings. Preserve the old use
// ID only when both the face and the edge are the actual remaining owners.
fn sew(
    source: &Source<'_>,
    prefix: &str,
    edges: &[Edge],
    patches: Vec<FacePatch<'_>>,
) -> Option<(Vec<Face>, Vec<Loop>, Vec<Coedge>)> {
    let mut fs = Vec::with_capacity(patches.len());
    let mut ls = Vec::with_capacity(patches.len());
    let mut cs = Vec::<Coedge>::new();
    let mut twin_places = vec![None; edges.len()];
    let mut paired = vec![false; edges.len()];
    for (fi, d) in patches.into_iter().enumerate() {
        let lid = if let Some(old) = d.old {
            source.ring(old)?.id.clone()
        } else {
            let id = LoopId(format!("{prefix}:ring:{fi}"));
            if source.b.loops.iter().any(|l| l.id == id) {
                return None;
            }
            id
        };
        let mut ids = Vec::with_capacity(d.uses.len());
        for (idx, orientation, pcurve) in d.uses {
            let e = edges.get(idx)?;
            let id = if let Some(old) = d.old.and_then(|f| source.use_at(f, &e.id)) {
                old.id.clone()
            } else {
                let id = CoedgeId(format!("{prefix}:use:{fi}:{idx}"));
                if source.uses.contains_key(&id) {
                    return None;
                }
                id
            };
            if paired[idx] {
                return None;
            }
            let twin = if let Some(j) = twin_places[idx].take() {
                let other: &mut Coedge = cs.get_mut(j)?;
                if other.orientation == orientation {
                    return None;
                }
                paired[idx] = true;
                other.twin = Some(id.clone());
                Some(other.id.clone())
            } else {
                twin_places[idx] = Some(cs.len());
                None
            };
            ids.push(id.clone());
            cs.push(Coedge {
                id,
                edge: e.id.clone(),
                orientation,
                pcurve,
                twin,
            });
        }
        ls.push(Loop {
            id: lid.clone(),
            coedges: ids,
        });
        let f = d.face;
        fs.push(Face {
            outer_loop: Some(lid),
            ..f
        });
    }
    if !paired.into_iter().all(|v| v) {
        return None;
    }
    Some((fs, ls, cs))
}

// Trim recipes for the four orthogonal support regions, in roles proven by
// Witness. Signed numbers refer to one shared analytic master, not geometry
// duplicated per face.
const PAIRS: [(usize, usize); 14] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
    (4, 5),
    (5, 6),
    (4, 7),
    (5, 8),
    (6, 8),
    (8, 7),
];
const RINGS: [&[i8]; 7] = [
    &[-4, -3, -2, -1],
    &[5, 11, -8, 4],
    &[1, 6, -9, -5],
    &[8, -14, -13, -7, 3],
    &[2, 7, -10, -6],
    &[9, 12, 14, -11],
    &[10, 13, -12],
];

fn round_trim(s: &Source<'_>, w: &Witness<'_>, new_face: FaceId) -> Option<BrepBodyV2> {
    let (q, x, k, r, l) = (w.q, w.x, w.k, w.r, w.l);
    let u = exact_sum(w.h, -r)?;
    let c = add(w.foot, k * u)?;
    let a = add(w.foot, -x * l)?;
    let z = add(c, -x * l)?;
    let pts = [
        add(a, q * r)?,
        add(w.foot, q * r)?,
        add(w.foot, x * r)?,
        a,
        add(z, q * r)?,
        add(c, q * r)?,
        add(c, x * r)?,
        add(z, k * r)?,
        add(c, k * r)?,
    ];
    let prefix = format!("{}:spherical-chain", new_face.0);
    let mut vertices = Vec::with_capacity(pts.len());
    for (i, &position) in pts.iter().enumerate() {
        let id = if i < 4 || i == 7 {
            s.vertex(position)?.clone()
        } else {
            let next = VertexId(format!("{prefix}:point:{i}"));
            if s.vertices.contains_key(&next) {
                return None;
            }
            next
        };
        vertices.push(Vertex { id, position });
    }
    let vid = |i: usize| vertices[i].id.clone();
    let mut edges = Vec::with_capacity(PAIRS.len());
    let mut rev = [false; 14];
    for (i, &(a, b)) in PAIRS.iter().enumerate() {
        if i < 4 {
            let e = w.base[i];
            rev[i] = e.start == vid(b);
            edges.push(e.clone());
            continue;
        }
        let old = match i {
            4..=7 => Some(w.rails[i - 4]),
            13 => Some(w.top[2]),
            _ => None,
        };
        let eid = if let Some(old) = old {
            // A shortened old master retains direction relative to its
            // surviving endpoint, whether that endpoint was start or end.
            rev[i] = if old.start == vid(a) || old.end == vid(b) {
                false
            } else if old.start == vid(b) || old.end == vid(a) {
                true
            } else {
                return None;
            };
            old.id.clone()
        } else {
            let next = EdgeId(format!("{prefix}:master:{i}"));
            if s.edge(&next).is_some() {
                return None;
            }
            next
        };
        let (na, nb) = if rev[i] { (b, a) } else { (a, b) };
        let curve = match i {
            9 => arc(chart(c, q, x), r),
            10 => arc(chart(z, q, k), r),
            11 => arc(chart(c, q, k), r),
            12 => arc(chart(c, x, k), r),
            _ => Curve3D::Line {
                start: pts[na],
                end: pts[nb],
            },
        };
        let domain = if matches!(curve, Curve3D::Arc { .. }) {
            ANGLE
        } else {
            UNIT
        };
        edges.push(Edge {
            id: eid,
            start: vid(na),
            end: vid(nb),
            curve,
            domain,
        });
    }
    let sid = FaceId(format!("{prefix}:sphere"));
    if s.b.faces.iter().any(|f| f.id == new_face || f.id == sid) {
        return None;
    }
    let ev =
        |surface: Surface3D, id: FaceId, domain: SurfaceDomain, orientation: Orientation| Face {
            surface,
            id,
            domain,
            orientation,
            outer_loop: None,
            inner_loops: vec![],
        };
    let admitted = [
        Some(w.base_face),
        Some(w.left),
        Some(w.straight),
        Some(w.end),
        Some(w.curved),
        None,
        None,
    ];
    let sf = chart(c, q, x);
    let walls = [
        Surface3D::Cylinder {
            frame: chart(w.foot, q, x),
            radius: r,
        },
        Surface3D::ExtrudedSurface {
            profile: arc(chart(c, q, k), r),
            displacement: -x * l,
        },
        Surface3D::Sphere {
            frame: sf,
            radius: r,
        },
    ];
    let chart_uv = |i, vi| match (i, vi) {
        (4, 1) => Some([0., 0.]),
        (4, 2) => Some([Q, 0.]),
        (4, 6) => Some([Q, u]),
        (4, 5) => Some([0., u]),
        (5, 4) => Some([0., 1.]),
        (5, 5) => Some([0., 0.]),
        (5, 8) => Some([Q, 0.]),
        (5, 7) => Some([Q, 1.]),
        (6, 5) => Some([0., 0.]),
        (6, 6) => Some([Q, 0.]),
        _ => None,
    };
    let mut patches = Vec::with_capacity(RINGS.len());
    for (i, ring) in RINGS.iter().enumerate() {
        let mut d = if i < 4 {
            let old = admitted[i]?;
            ev(
                old.surface.clone(),
                old.id.clone(),
                old.domain,
                old.orientation,
            )
        } else {
            let id = match i {
                4 => w.curved.id.clone(),
                5 => new_face.clone(),
                _ => sid.clone(),
            };
            let v = match i {
                4 => pr(0., u),
                5 => UNIT,
                _ => ANGLE,
            };
            ev(
                walls[i - 4].clone(),
                id,
                SurfaceDomain { u: ANGLE, v },
                Orientation::Forward,
            )
        };
        let mut rows = Vec::with_capacity(ring.len());
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for &signed in *ring {
            let idx = usize::from(signed.unsigned_abs()) - 1;
            let (a, b) = PAIRS[idx];
            let (from, to) = if signed > 0 { (a, b) } else { (b, a) };
            let e = &edges[idx];
            let direction = if (signed > 0) ^ rev[idx] {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            let trim = directed(e, direction)?;
            let pcurve = match d.surface {
                Surface3D::Plane { frame } => {
                    for v in [from, to] {
                        let uv = project(frame, pts[v])?;
                        for j in 0..2 {
                            lo[j] = lo[j].min(uv[j]);
                            hi[j] = hi[j].max(uv[j]);
                        }
                    }
                    if i == 0 {
                        let co = s.use_at(w.base_face, &e.id)?;
                        if direction != co.orientation {
                            return None;
                        }
                        co.pcurve.clone()
                    } else {
                        plane_use(frame, trim)?
                    }
                }
                Surface3D::Sphere { .. } if signed == 13 => pc_line([Q, 0.], [Q, Q]),
                Surface3D::Sphere { .. } if signed == -12 => pc_line([0., Q], [0., 0.]),
                _ => pc_line(chart_uv(i, from)?, chart_uv(i, to)?),
            };
            rows.push((idx, direction, pcurve));
        }
        if (1..4).contains(&i) {
            d.domain = SurfaceDomain {
                u: pr(lo[0], hi[0]),
                v: pr(lo[1], hi[1]),
            };
        }
        patches.push(FacePatch {
            old: admitted[i],
            face: d,
            uses: rows,
        });
    }
    let (faces, loops, coedges) = sew(s, &prefix, &edges, patches)?;
    Some(BrepBodyV2 {
        schema: s.b.schema.clone(),
        id: s.b.id.clone(),
        placement: s.b.placement,
        shells: vec![Shell {
            id: s.b.shells[0].id.clone(),
            kind: ShellKind::Outer,
            faces: faces.iter().map(|f| f.id.clone()).collect(),
        }],
        faces,
        loops,
        coedges,
        edges,
        vertices,
    })
}

pub(super) fn picked_mixed(b: &BrepBodyV2, ids: &[EdgeId]) -> bool {
    let [a, c] = ids else {
        return false;
    };
    if a == c {
        return false;
    }
    let geom = |id: &EdgeId| b.edges.iter().find(|e| e.id == *id).map(|e| &e.curve);
    matches!(
        (geom(a), geom(c)),
        (Some(Curve3D::Line { .. }), Some(Curve3D::Arc { .. }))
            | (Some(Curve3D::Arc { .. }), Some(Curve3D::Line { .. }))
    )
}

// The caller already validated the original body. Structural sizing here is
// merely an upper bound; SourceWitness checks exact source masters and uses.
pub(super) fn roll(
    b: &BrepBodyV2,
    ids: &[EdgeId],
    r: f64,
    new_face: FaceId,
    t: f64,
) -> ResultV2<EditedBody> {
    let [a, c] = ids else {
        return Err(unsupported(
            "exact mixed corner requires two selected masters",
        ));
    };
    if new_face.0.trim().is_empty() || new_face.0.chars().any(char::is_control) {
        return Err(BrepV2Error::InvalidParameter {
            field: "new_face",
            reason: "requires a nonempty stable face ID".into(),
        });
    }
    let s = Source::index(b).ok_or_else(|| {
        unsupported("mixed chain requires one bounded outer section without holes or extra trims")
    })?;
    let w=source_witness(&s,a,c,r,t).ok_or_else(||unsupported("selected line and quarter-arc do not prove one tangent equal-radius corner with normal owners"))?;
    let after = round_trim(&s, &w, new_face).ok_or_else(|| {
        unsupported("exact analytic corner trim or persistent ID could not be authored")
    })?;
    validate::validate(&after, t)?;
    let mut evolution = lineage(b, &after);
    for (before, result) in [(w.top[0], &after.edges[8]), (w.top[1], &after.edges[9])] {
        let reference = |e: &Edge| TopologyRef {
            body: b.id.clone(),
            entity: TopologyId::Edge(e.id.clone()),
        };
        let from = reference(before);
        let to = reference(result);
        if !evolution.deleted.contains(&from) || !evolution.created.contains(&to) {
            return Err(unsupported(
                "mixed roll could not reserve unambiguous same-kind edge ancestry",
            ));
        }
        evolution.deleted.retain(|x| *x != from);
        evolution.created.retain(|x| *x != to);
        evolution.preserved.push(PreservedTopology { from, to });
    }
    Ok(EditedBody {
        body: after,
        evolution,
    })
}

#[cfg(test)]
#[path = "edge_chain_seam_tests.rs"]
mod tests;
