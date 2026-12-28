//! Add a bounded straight aperture to a pre-existing planar solid shell.
//! The cutter is proved to start inside material, to meet exactly the two
//! supplied face regions, and to miss every other old boundary. It is not a
//! mesh Boolean or a reconstruction of wall thickness from scene labels.
use crate::brep::v2::{
    edit::{frame, normal, parameter, same_ids, unstable, unsupported, EditedBody, Graph},
    measure::{interval_norm, Iv},
    *,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

const OP: &str = "cut_planar_wall_opening";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type R<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];

fn uncertain(why: &str) -> BrepV2Error {
    unstable(OP, why)
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn vec(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
fn add(a: f64, b: f64) -> R<f64> {
    let z = a + b;
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    if z.is_finite() && small - (z - large) == 0. {
        Ok(z)
    } else {
        Err(uncertain(
            "aperture coordinate is not exactly representable",
        ))
    }
}
fn mul(a: f64, b: f64) -> R<f64> {
    let z = a * b;
    if z.is_finite()
        && (a == 0.
            || b == 0.
            || a.abs() == 1.
            || b.abs() == 1.
            || (z.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984. && a.mul_add(b, -z) == 0.))
    {
        Ok(z)
    } else {
        Err(uncertain(
            "aperture jamb chart is not exactly representable",
        ))
    }
}

#[derive(Clone, Copy)]
struct Axis(usize, f64);
impl Axis {
    fn new(x: Vec3) -> R<Self> {
        let p = xyz(x);
        let k = p
            .iter()
            .position(|v| v.abs() == 1.)
            .ok_or_else(|| unsupported(OP, "requires signed-cardinal wall charts"))?;
        if p.iter().enumerate().any(|(i, &x)| i != k && x != 0.) {
            return Err(unsupported(OP, "requires signed-cardinal wall charts"));
        }
        Ok(Self(k, p[k]))
    }
}
#[derive(Clone, Copy)]
struct Chart {
    p: [f64; 3],
    u: Axis,
    v: Axis,
    n: Axis,
}
impl Chart {
    fn new(f: &Face) -> R<Self> {
        let f0 = frame(f, OP)?;
        let u = Axis::new(f0.x_axis)?;
        let v = Axis::new(f0.y_axis)?;
        let n = Axis::new(normal(f, OP)?)?;
        if u.0 == v.0 || v.0 == n.0 || n.0 == u.0 {
            return Err(unsupported(OP, "wall chart axes must be independent"));
        }
        Ok(Self {
            p: xyz(f0.origin),
            u,
            v,
            n,
        })
    }
    fn lift(self, p: Uv) -> R<Vec3> {
        let mut q = self.p;
        q[self.u.0] = add(q[self.u.0], self.u.1 * p[0])?;
        q[self.v.0] = add(q[self.v.0], self.v.1 * p[1])?;
        Ok(vec(q))
    }
    fn project(self, p: Vec3) -> R<Uv> {
        let p = xyz(p);
        if p[self.n.0] != self.p[self.n.0] {
            return Err(uncertain("wall endpoint does not lie on its exact support"));
        }
        Ok([
            add(p[self.u.0], -self.p[self.u.0])? * self.u.1,
            add(p[self.v.0], -self.p[self.v.0])? * self.v.1,
        ])
    }
}

fn edges(r: &[Uv]) -> impl Iterator<Item = (Uv, Uv)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}
fn diff(a: f64, b: f64) -> Iv {
    Iv::exact(a).minus(Iv::exact(b))
}
fn cross(a: Uv, b: Uv, p: Uv) -> Iv {
    diff(b[0], a[0])
        .times(diff(p[1], a[1]))
        .minus(diff(b[1], a[1]).times(diff(p[0], a[0])))
}
fn margin(a: Uv, b: Uv, t: f64) -> f64 {
    interval_norm([diff(b[0], a[0]), diff(b[1], a[1]), Iv::exact(0.)])
        .scale(t)
        .hi
}
fn orientation(r: &[Uv], t: f64) -> R<f64> {
    let s = cross(r[0], r[1], r[2]);
    let w = if s.lo > 0. {
        1.
    } else if s.hi < 0. {
        -1.
    } else {
        return Err(uncertain("marginal aperture winding"));
    };
    // Each edge must strictly contain every nonincident point on one side.
    // This simultaneously proves simplicity, convexity, and distinct corners.
    for (i, (a, b)) in edges(r).enumerate() {
        let m = margin(a, b, t);
        if !m.is_finite()
            || r.iter()
                .enumerate()
                .filter(|(j, _)| *j != i && *j != (i + 1) % r.len())
                .any(|(_, p)| cross(a, b, *p).scale(w).lo <= m)
        {
            return Err(unsupported(
                OP,
                "requires a strict convex aperture with tolerance clearance",
            ));
        }
    }
    Ok(w)
}

fn separates(a: Uv, b: Uv, poly: &[Uv], t: f64) -> bool {
    let m = margin(a, b, t);
    m.is_finite()
        && (poly.iter().all(|&p| cross(a, b, p).lo > m)
            || poly.iter().all(|&p| cross(a, b, p).hi < -m))
}
fn segment_apart(a: Uv, b: Uv, profile: &[Uv], w: f64, t: f64) -> bool {
    // Convex polygon/segment SAT: either their line or one profile edge is
    // a separating axis. Do not accept a tolerance band as a usable gap.
    separates(a, b, profile, t)
        || edges(profile).any(|(u, v)| {
            let m = margin(u, v, t);
            m.is_finite() && cross(u, v, a).scale(w).hi < -m && cross(u, v, b).scale(w).hi < -m
        })
}
fn inside(p: Uv, r: &[Uv]) -> R<bool> {
    let mut in_r = false;
    for (a, b) in edges(r) {
        if (a[1] > p[1]) == (b[1] > p[1]) {
            continue;
        }
        let s = cross(a, b, p);
        let sign = if s.lo > 0. {
            true
        } else if s.hi < 0. {
            false
        } else {
            return Err(uncertain("point lies in unresolved trim side band"));
        };
        if sign == (b[1] > a[1]) {
            in_r = !in_r;
        }
    }
    Ok(in_r)
}

struct Index<'a> {
    loops: BTreeMap<LoopId, &'a Loop>,
    uses: BTreeMap<CoedgeId, &'a Coedge>,
    edges: BTreeMap<EdgeId, &'a Edge>,
    vertices: BTreeMap<VertexId, Vec3>,
}
impl<'a> Index<'a> {
    fn new(body: &'a BrepBodyV2) -> Self {
        Self {
            loops: body.loops.iter().map(|r| (r.id.clone(), r)).collect(),
            uses: body.coedges.iter().map(|r| (r.id.clone(), r)).collect(),
            edges: body.edges.iter().map(|r| (r.id.clone(), r)).collect(),
            vertices: body
                .vertices
                .iter()
                .map(|r| (r.id.clone(), r.position))
                .collect(),
        }
    }
    fn endpoints(&self, id: &CoedgeId) -> (Vec3, Vec3) {
        let c = self.uses[id];
        let e = self.edges[&c.edge];
        let (a, b) = (self.vertices[&e.start], self.vertices[&e.end]);
        if c.orientation == Orientation::Forward {
            (a, b)
        } else {
            (b, a)
        }
    }
    fn rings(&self, f: &Face) -> R<Vec<&'a Loop>> {
        let id = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| unsupported(OP, "planar wall must have a bounded outer loop"))?;
        Ok(std::iter::once(id)
            .chain(&f.inner_loops)
            .map(|id| self.loops[id])
            .collect())
    }
    fn certifies_entry(&self, f: &Face, chart: Chart, profile: &[Uv], t: f64) -> R<()> {
        let w = orientation(profile, t)?;
        for (i, ring) in self.rings(f)?.into_iter().enumerate() {
            let mut polygon = Vec::new();
            for id in &ring.coedges {
                let (a, b) = self.endpoints(id);
                let (u, v) = (chart.project(a)?, chart.project(b)?);
                let c = self.uses[id];
                let (x, y) = if c.orientation == Orientation::Forward {
                    (a, b)
                } else {
                    (b, a)
                };
                if self.edges[&c.edge].curve != (Curve3D::Line { start: x, end: y }) {
                    return Err(uncertain(
                        "source wall line master does not agree exactly with its endpoints",
                    ));
                }
                let PCurve2D::Line { start, end, .. } = self.uses[id].pcurve else {
                    return Err(unsupported(OP, "nonlinear source wall boundary"));
                };
                if (u, v) != (start, end) {
                    return Err(uncertain(
                        "source wall trim does not agree exactly with its edge endpoints",
                    ));
                }
                polygon.push(u);
            }
            // Check every old segment against the entire new convex region:
            // this also rejects a prior hole entirely swallowed by the new
            // polygon even if no new edge crosses the old hole's boundary.
            if !edges(&polygon).all(|(a, b)| segment_apart(a, b, profile, w, t))
                || inside(profile[0], &polygon)? != (i == 0)
            {
                return Err(uncertain(
                    "aperture meets an existing rim or leaves the wall region",
                ));
            }
        }
        Ok(())
    }
}

struct Bounds {
    lo: [f64; 3],
    hi: [f64; 3],
}
impl Bounds {
    fn include(&mut self, p: [Iv; 3]) -> R<()> {
        for i in 0..3 {
            if !p[i].lo.is_finite() || !p[i].hi.is_finite() {
                return Err(uncertain("boundary enclosure is not finite"));
            }
            self.lo[i] = self.lo[i].min(p[i].lo);
            self.hi[i] = self.hi[i].max(p[i].hi);
        }
        Ok(())
    }
    fn of(points: impl IntoIterator<Item = Vec3>) -> Self {
        let mut b = Self {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        for p in points {
            let p = xyz(p);
            for i in 0..3 {
                b.lo[i] = b.lo[i].min(p[i]);
                b.hi[i] = b.hi[i].max(p[i]);
            }
        }
        b
    }
    fn apart(&self, p: &Self, t: f64) -> bool {
        (0..3).any(|i| diff(self.lo[i], p.hi[i]).lo > t || diff(p.lo[i], self.hi[i]).lo > t)
    }
}
fn prove_transit(
    body: &BrepBodyV2,
    ix: &Index<'_>,
    entry: &FaceId,
    exit: &FaceId,
    prism: &[Vec3],
    t: f64,
) -> R<()> {
    let b = Bounds::of(prism.iter().copied());
    for f in &body.faces {
        if &f.id == entry || &f.id == exit {
            continue;
        }
        let p = frame(f, OP)?;
        let (origin, u, v) = (xyz(p.origin), xyz(p.x_axis), xyz(p.y_axis));
        let lift = |q: Uv| {
            std::array::from_fn(|i| {
                Iv::exact(origin[i])
                    .plus(Iv::exact(u[i]).scale(q[0]))
                    .plus(Iv::exact(v[i]).scale(q[1]))
            })
        };
        let mut boundary = Bounds::of([]);
        for l in ix.rings(f)? {
            for id in &l.coedges {
                let c = ix.uses[id];
                let (a, b) = ix.endpoints(id);
                let Curve3D::Line { start: x, end: y } = ix.edges[&c.edge].curve else {
                    return Err(unsupported(OP, "requires linear boundary enclosure"));
                };
                let PCurve2D::Line { start, end, .. } = c.pcurve else {
                    return Err(unsupported(OP, "requires linear boundary enclosure"));
                };
                for v in [a, b, x, y] {
                    boundary.include(xyz(v).map(Iv::exact))?;
                }
                boundary.include(lift(start))?;
                boundary.include(lift(end))?;
            }
        }
        // Every finite straight trim and the planar region it bounds lie in
        // the convex hull of endpoints. Enclose both the actual affine face
        // trims and the physical masters, not just the stored vertex samples.
        if !b.apart(&boundary, t) {
            return Err(uncertain(
                "cannot certify the aperture prism misses a third face",
            ));
        }
    }
    Ok(())
}

struct Keys {
    pv: VertexId,
    qv: VertexId,
    p: EdgeId,
    q: EdgeId,
    link: EdgeId,
    cp: CoedgeId,
    cq: CoedgeId,
    jamb: [CoedgeId; 4],
    face: FaceId,
    rim: LoopId,
}
fn choose_keys(prefix: &str, n: usize) -> Vec<Keys> {
    (0..n)
        .map(|i| {
            let id = |kind| format!("{prefix}{kind}:{i}");
            Keys {
                pv: VertexId(id("pv")),
                qv: VertexId(id("qv")),
                p: EdgeId(id("pe")),
                q: EdgeId(id("qe")),
                link: EdgeId(id("link")),
                cp: CoedgeId(id("pc")),
                cq: CoedgeId(id("qc")),
                jamb: [
                    CoedgeId(id("ja")),
                    CoedgeId(id("jb")),
                    CoedgeId(id("jc")),
                    CoedgeId(id("jd")),
                ],
                face: FaceId(id("jamb")),
                rim: LoopId(id("ring")),
            }
        })
        .collect()
}
fn opening_keys(outer_rim: &LoopId, count: usize) -> (LoopId, Vec<Keys>) {
    let prefix = format!("wall-opening:{}:{}:", outer_rim.0.len(), outer_rim.0);
    (LoopId(format!("{prefix}exit")), choose_keys(&prefix, count))
}
fn line(id: &EdgeId, a: &VertexId, b: &VertexId, start: Vec3, end: Vec3) -> Edge {
    Edge {
        id: id.clone(),
        start: a.clone(),
        end: b.clone(),
        curve: Curve3D::Line { start, end },
        domain: UNIT,
    }
}
fn use_line(
    id: &CoedgeId,
    twin: &CoedgeId,
    edge: &EdgeId,
    orientation: Orientation,
    start: Uv,
    end: Uv,
) -> Coedge {
    Coedge {
        id: id.clone(),
        edge: edge.clone(),
        twin: Some(twin.clone()),
        orientation,
        pcurve: PCurve2D::Line {
            start,
            end,
            domain: UNIT,
        },
    }
}
fn jamb_frame(a: Vec3, b: Vec3, v: Vec3, t: f64) -> R<(Plane, f64)> {
    let q = xyz(a);
    let p = xyz(b);
    let d = [add(q[0], -p[0])?, add(q[1], -p[1])?, add(q[2], -p[2])?];
    let len = d[0].hypot(d[1]).hypot(d[2]);
    if !len.is_finite() || len.next_down() <= t {
        return Err(uncertain("sub-tolerance aperture edge"));
    }
    let u = vec(d.map(|x| x / len));
    for (u, d) in xyz(u).into_iter().zip(d) {
        if mul(u, len)? != d {
            return Err(uncertain("aperture jamb affine chart loses the rail"));
        }
    }
    let chart = Plane {
        origin: b,
        x_axis: u,
        y_axis: v,
        normal: u.cross(v),
    };
    RigidPlacement::try_from(chart)?;
    Ok((chart, len))
}

/// Cut one exact planar portal through a proved material span of a closed
/// plane/line shell. Profile is in the entry face's authored UV chart (m).
/// Entry and exit are an explicit opposed pair, not deduced from body shape.
/// `new_outer_rim` must be a fresh persistent ID for this document lifetime.
pub fn cut_planar_wall_opening(
    body: &BrepBodyV2,
    entry: &FaceId,
    exit: &FaceId,
    profile: &[Uv],
    new_outer_rim: LoopId,
    tolerance: f64,
) -> R<EditedBody> {
    cut_openings_in_chart(body, entry, exit, &[(profile, &new_outer_rim)], tolerance)
}

const MAX_WALL_OPENINGS_MM: usize = 32;

fn cut_openings_in_chart(
    body: &BrepBodyV2,
    entry: &FaceId,
    exit: &FaceId,
    openings: &[(&[Uv], &LoopId)],
    tolerance: f64,
) -> R<EditedBody> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(parameter("tolerance", "expected positive finite tolerance"));
    }
    if entry == exit {
        return Err(parameter(
            "faces",
            "entry and exit must be distinct wall faces",
        ));
    }
    if openings.is_empty() || openings.len() > MAX_WALL_OPENINGS_MM {
        return Err(parameter(
            "profile",
            "expected bounded nonempty wall apertures",
        ));
    }
    for &(profile, new_outer_rim) in openings {
        if body.coedges.len() > 4096
            || !(3..=32).contains(&profile.len())
            || profile.iter().flatten().any(|x| !x.is_finite())
        {
            return Err(parameter(
                "profile",
                "expected 3 to 32 finite profile points on a bounded shell",
            ));
        }
        if new_outer_rim.0.trim().is_empty()
            || new_outer_rim.0.len() > 256
            || new_outer_rim.0.chars().any(char::is_control)
        {
            return Err(parameter(
                "new_outer_rim",
                "expected a bounded fresh rim identifier",
            ));
        }
    }
    Graph::build(body, tolerance)?.require_planar_closed(body, OP)?;
    let lookup = |id: &FaceId| {
        body.faces
            .iter()
            .position(|f| &f.id == id)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(id.clone())))
    };
    let (entry_pos, exit_pos) = (lookup(entry)?, lookup(exit)?);
    let (outer, inner) = (&body.faces[entry_pos], &body.faces[exit_pos]);
    let (a, b) = (Chart::new(outer)?, Chart::new(inner)?);
    if a.n.0 != b.n.0 || a.n.1 != -b.n.1 {
        return Err(unsupported(OP, "requires exactly opposed wall faces"));
    }
    let thickness = add(a.p[a.n.0], -b.p[b.n.0])? * a.n.1;
    if thickness.next_down() <= tolerance {
        return Err(uncertain(
            "wall has no certified material thickness in the entry direction",
        ));
    }

    let mut evolution = same_ids(body);
    let used: BTreeSet<_> = evolution
        .preserved
        .iter()
        .map(|x| x.from.entity.clone())
        .collect();
    let ix = Index::new(body);
    let mut fresh = BTreeSet::new();
    let mut accepted: Vec<Vec<Uv>> = Vec::with_capacity(openings.len());
    let unit_inward = -normal(outer, OP)?;
    let mut candidate = body.clone();
    for &(profile, new_outer_rim) in openings {
        let mut input: Vec<_> = profile
            .iter()
            .map(|p| p.map(|x| if x == 0. { 0. } else { x }))
            .collect();
        let desired = if outer.orientation == Orientation::Forward {
            -1.
        } else {
            1.
        };
        if orientation(&input, tolerance)? != desired {
            input.reverse();
        }
        let k = (0..input.len())
            .min_by(|&i, &j| {
                input[i][0]
                    .total_cmp(&input[j][0])
                    .then(input[i][1].total_cmp(&input[j][1]))
            })
            .unwrap();
        input.rotate_left(k);
        let p = input.iter().map(|&p| a.lift(p)).collect::<R<Vec<_>>>()?;
        let q: Vec<_> = p
            .iter()
            .map(|&v| {
                let mut v = xyz(v);
                v[a.n.0] = b.p[b.n.0];
                vec(v)
            })
            .collect();
        let exit_uv = q.iter().map(|&p| b.project(p)).collect::<R<Vec<_>>>()?;
        ix.certifies_entry(outer, a, &input, tolerance)?;
        ix.certifies_entry(inner, b, &exit_uv, tolerance)?;
        let prism = p.iter().chain(&q).copied().collect::<Vec<_>>();
        prove_transit(body, &ix, entry, exit, &prism, tolerance)?;
        // Parallel extrusion through the same pair of cardinal supports: strict
        // separation of convex entry profiles proves their entire prisms disjoint.
        // Use both polygons' outward edge axes (convex polygon SAT), with the
        // same interval margins as the original opening/rim separation proof.
        for earlier in &accepted {
            let apart = |p: &[Uv], q: &[Uv]| {
                edges(p).any(|(u, v)| {
                    let m = margin(u, v, tolerance);
                    m.is_finite()
                        && q.iter()
                            .all(|&point| cross(u, v, point).scale(desired).hi < -m)
                })
            };
            if !apart(&input, earlier) && !apart(earlier, &input) {
                return Err(uncertain(
                    "apertures overlap or meet the tolerance clearance band",
                ));
            }
        }
        // A single, embedded closed shell, with the prism entering it inward at
        // every entry corner and meeting no other boundary, proves a material
        // path all the way to the supplied outward exit. No sample is used here.

        let (new_inner_rim, keys) = opening_keys(new_outer_rim, p.len());
        let mut additions = vec![
            TopologyId::Loop(new_outer_rim.clone()),
            TopologyId::Loop(new_inner_rim.clone()),
        ];
        for k in &keys {
            additions.extend([
                TopologyId::Face(k.face.clone()),
                TopologyId::Loop(k.rim.clone()),
                TopologyId::Vertex(k.pv.clone()),
                TopologyId::Vertex(k.qv.clone()),
                TopologyId::Edge(k.p.clone()),
                TopologyId::Edge(k.q.clone()),
                TopologyId::Edge(k.link.clone()),
                TopologyId::Coedge(k.cp.clone()),
                TopologyId::Coedge(k.cq.clone()),
            ]);
            additions.extend(k.jamb.iter().cloned().map(TopologyId::Coedge));
        }
        for id in additions {
            if used.contains(&id) || !fresh.insert(id.clone()) {
                return Err(BrepV2Error::DuplicateId(id));
            }
        }

        let n = keys.len();
        candidate.faces[entry_pos]
            .inner_loops
            .push(new_outer_rim.clone());
        candidate.faces[exit_pos]
            .inner_loops
            .push(new_inner_rim.clone());
        candidate.loops.push(Loop {
            id: new_outer_rim.clone(),
            coedges: keys.iter().map(|k| k.cp.clone()).collect(),
        });
        candidate.loops.push(Loop {
            id: new_inner_rim,
            coedges: keys.iter().rev().map(|k| k.cq.clone()).collect(),
        });
        for i in 0..n {
            let j = (i + 1) % n;
            let k = &keys[i];
            let next = &keys[j];
            let prev = &keys[(i + n - 1) % n];
            candidate.vertices.extend([
                Vertex {
                    id: k.pv.clone(),
                    position: p[i],
                },
                Vertex {
                    id: k.qv.clone(),
                    position: q[i],
                },
            ]);
            candidate.edges.extend([
                line(&k.p, &k.pv, &next.pv, p[i], p[j]),
                line(&k.q, &k.qv, &next.qv, q[i], q[j]),
                line(&k.link, &k.pv, &k.qv, p[i], q[i]),
            ]);
            candidate.coedges.extend([
                use_line(
                    &k.cp,
                    &k.jamb[0],
                    &k.p,
                    Orientation::Forward,
                    input[i],
                    input[j],
                ),
                use_line(
                    &k.cq,
                    &k.jamb[2],
                    &k.q,
                    Orientation::Reversed,
                    exit_uv[j],
                    exit_uv[i],
                ),
            ]);
            let (f, w) = jamb_frame(p[i], p[j], unit_inward, tolerance)?;
            let uv = [[0., 0.], [w, 0.], [w, thickness], [0., thickness]];
            candidate.coedges.extend([
                use_line(&k.jamb[0], &k.cp, &k.p, Orientation::Reversed, uv[0], uv[1]),
                use_line(
                    &k.jamb[1],
                    &prev.jamb[3],
                    &k.link,
                    Orientation::Forward,
                    uv[1],
                    uv[2],
                ),
                use_line(&k.jamb[2], &k.cq, &k.q, Orientation::Forward, uv[2], uv[3]),
                use_line(
                    &k.jamb[3],
                    &next.jamb[1],
                    &next.link,
                    Orientation::Reversed,
                    uv[3],
                    uv[0],
                ),
            ]);
            candidate.loops.push(Loop {
                id: k.rim.clone(),
                coedges: k.jamb.to_vec(),
            });
            candidate.shells[0].faces.push(k.face.clone());
            candidate.faces.push(Face {
                id: k.face.clone(),
                surface: Surface3D::Plane { frame: f },
                domain: SurfaceDomain {
                    u: ParameterRange { min: 0., max: w },
                    v: ParameterRange {
                        min: 0.,
                        max: thickness,
                    },
                },
                orientation: Orientation::Forward,
                outer_loop: Some(k.rim.clone()),
                inner_loops: vec![],
            });
        }
        accepted.push(input);
    }
    validate::validate(&candidate, tolerance)?;
    evolution.created = fresh
        .into_iter()
        .map(|entity| TopologyRef {
            body: body.id.clone(),
            entity,
        })
        .collect();
    Ok(EditedBody {
        body: candidate,
        evolution,
    })
}

#[path = "planar_wall_opening_move.rs"]
mod move_opening;
pub use move_opening::move_planar_wall_opening;

#[path = "planar_wall_opening_mm.rs"]
mod opening_mm;
pub(in crate::brep::v2) use opening_mm::read_opening_rows;
pub(in crate::brep::v2) use opening_mm::recode_wall_step_mm;
pub use opening_mm::{
    cut_planar_wall_opening_mm, cut_planar_wall_openings_mm, move_planar_wall_opening_mm,
    PlanarWallOpeningMmV2,
};

#[cfg(test)]
#[path = "planar_wall_opening_tests.rs"]
mod tests;

#[path = "../edit_face_partition.rs"]
mod face_partition;
pub(in crate::brep::v2) use face_partition::try_push_pull_partition;
pub use face_partition::{inset_rectangle, partition_rectangle};
