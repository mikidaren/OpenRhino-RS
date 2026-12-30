//! One physical radial opening across an existing meridian seam of a full tube.
//! Splice the aperture into the four actual chart boundaries and retain the
//! original cap rails and the opposite seam.
use super::*;

const SEAM: &str = "radial-seam/";

fn aux(s: &str) -> String {
    format!("{SEAM}{s}")
}
fn generated(s: &str) -> bool {
    s.starts_with(SEAM) || s.starts_with(TAG)
}
fn changed_rail(id: &EdgeId) -> EdgeId {
    EdgeId(aux(&format!("rail/{}", id.0)))
}
fn upper_use(id: &CoedgeId) -> CoedgeId {
    CoedgeId(aux(&format!("use/{}/upper", id.0)))
}

#[derive(Clone)]
struct Use {
    coedge: Coedge,
    ring: LoopId,
    u: f64,
    far: f64,
    negative: bool,
}
#[derive(Clone)]
struct Rail {
    edge: Edge,
    uses: Vec<Use>,
}
pub(super) struct Window {
    cut: Cut,
    outer: FaceId,
    inner: FaceId,
    rails: [Rail; 2],
}

pub(crate) fn candidate(body: &BrepBodyV2) -> bool {
    body.vertices
        .iter()
        .any(|v| v.id.0 == "radial-seam/vertex/0")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Meridian {
    Plus,
    Minus,
}

impl Meridian {
    fn of_use(u: f64) -> Option<Self> {
        if u == 0. || u == TAU {
            Some(Self::Plus)
        } else if u == PI {
            Some(Self::Minus)
        } else {
            None
        }
    }

    fn local(a: ParameterRange) -> Option<(Self, ParameterRange)> {
        if !proper(a) || a.max - a.min >= PI {
            return None;
        }
        [
            (-TAU, Self::Plus),
            (-PI, Self::Minus),
            (0., Self::Plus),
            (PI, Self::Minus),
            (TAU, Self::Plus),
        ]
        .into_iter()
        .find(|(offset, _)| a.min < *offset && *offset < a.max)
        .map(|(offset, seam)| (seam, rng(a.min - offset, a.max - offset)))
    }

    // Exact change of angular datum; the same involution recovers the
    // source frame without evaluating sin(pi) or moving a physical rail.
    fn frame(self, mut s: Skin) -> Skin {
        if self == Self::Minus {
            s.f.x_axis = -s.f.x_axis;
            s.f.y_axis = -s.f.y_axis;
        }
        s
    }
}

pub(super) fn requested(body: &BrepBodyV2, a: ParameterRange) -> bool {
    Meridian::local(a).is_some() && body.faces.iter().filter(|f| skin_on_chart(f).is_ok()).count() == 4
}

fn body_cut(
    body: &BrepBodyV2,
    outer: &FaceId,
    inner: &FaceId,
    seam: Meridian,
    a: ParameterRange,
    h: ParameterRange,
    t: f64,
) -> R<Cut> {
    if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || named(body)
        || body.vertices.iter().any(|v| generated(&v.id.0))
        || body.edges.iter().any(|e| generated(&e.id.0))
        || body.coedges.iter().any(|c| generated(&c.id.0))
        || body.loops.iter().any(|l| generated(&l.id.0))
        || body.faces.iter().any(|f| generated(&f.id.0))
    {
        return Err(err("seam opening requires the original closed tube"));
    }
    let find = |id: &FaceId| {
        body.faces
            .iter()
            .find(|f| &f.id == id)
            .ok_or_else(|| err("selected tube skin does not exist"))
    };
    let out = skin_on_chart(find(outer)?)?;
    let inn = skin_on_chart(find(inner)?)?;
    let z = out.f.normal;
    let height = out.d.dot(z);
    if !(proper(a)
        && proper(h)
        && a.min < 0.
        && a.max > 0.
        && a.max - a.min < PI
        && height > t
        && out.d == z * height
        && out.d == inn.d
        && out.v == inn.v
        && out.f.origin == inn.f.origin
        && out.f.x_axis == inn.f.x_axis
        && out.f.y_axis == -inn.f.y_axis
        && z == -inn.f.normal
        && out.r - inn.r > 4. * t
        && inn.r > t
        && (vecscale(out.f.origin) + out.r + height) * 512. * f64::EPSILON < t)
    {
        return Err(err(
            "expected a radial interval across one shared tube seam",
        ));
    }
    let halo = 16. * t;
    if [PI + a.min, -a.min, a.max, PI - a.max]
        .into_iter()
        .any(|q| q * inn.r <= halo)
        || [h.min - out.v.min, out.v.max - h.max, h.max - h.min]
            .into_iter()
            .any(|q| q * height <= halo)
    {
        return Err(err(
            "seam aperture must be clear of the other seam and the caps",
        ));
    }
    Ok(Cut {
        out: seam.frame(out),
        inn: seam.frame(inn),
        a,
        h,
        height,
    })
}

fn faces(body: &BrepBodyV2, c: Cut, seam: Meridian) -> R<[[&Face; 2]; 2]> {
    let mut skins = [[None, None]; 2];
    let mut caps = [false, false];
    for f in &body.faces {
        if let Surface3D::Plane { frame } = f.surface {
            let offset = (frame.origin - c.out.f.origin).dot(c.out.f.normal);
            let ends = [c.out.v.min * c.height, c.out.v.max * c.height];
            let level = usize::from(offset != ends[0]);
            if !(frame.normal == c.out.f.normal || frame.normal == -c.out.f.normal)
                || offset != ends[level]
                || f.inner_loops.len() != 1
                || std::mem::replace(&mut caps[level], true)
            {
                return Err(err("tube must have its two original annular caps"));
            }
            continue;
        }
        let s = skin_on_chart(f)?;
        let radius = if s.r == c.out.r {
            0
        } else if s.r == c.inn.r {
            1
        } else {
            return Err(err("unrelated radial support in the aperture path"));
        };
        let half = if s.u == rng(0., PI) {
            0
        } else if s.u == rng(PI, TAU) {
            1
        } else {
            return Err(err("expected two authored half-turn skins per tube wall"));
        };
        let expected = seam.frame([c.out, c.inn][radius]);
        if s.f != expected.f
            || s.d != expected.d || s.v != expected.v
            || !f.inner_loops.is_empty()
            || skins[radius][half].replace(f).is_some()
        {
            return Err(err("tube charts do not share one meridian seam"));
        }
    }
    let [[Some(a), Some(b)], [Some(x), Some(y)]] = skins else {
        return Err(err("incomplete concentric tube skins"));
    };
    if !caps.into_iter().all(|x| x) {
        return Err(err("incomplete tube caps"));
    }
    Ok([[a, b], [x, y]])
}

fn admit(
    body: &BrepBodyV2,
    outer: &FaceId,
    inner: &FaceId,
    a: ParameterRange,
    h: ParameterRange,
    t: f64,
) -> R<Window> {
    let (seam, a) =
        Meridian::local(a).ok_or_else(|| err("angle must span one actual tube meridian"))?;
    admit_reduced(body, outer, inner, seam, a, h, t)
}

fn admit_reduced(
    body: &BrepBodyV2,
    outer: &FaceId,
    inner: &FaceId,
    seam: Meridian,
    a: ParameterRange,
    h: ParameterRange,
    t: f64,
) -> R<Window> {
    let c = body_cut(body, outer, inner, seam, a, h, t)?;
    let walls = faces(body, c, seam)?;
    let vertices: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|x| (&x.id, x)).collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let mut rails = Vec::new();
    for (radius, pair) in walls.into_iter().enumerate() {
        let mut uses = Vec::new();
        for f in pair {
            let ring = f
                .outer_loop
                .as_ref()
                .ok_or_else(|| err("missing tube skin loop"))?;
            let r = loops
                .get(ring)
                .filter(|l| l.coedges.len() == 4)
                .ok_or_else(|| err("expected the owned tube wall cycle"))?;
            let mut choices = r.coedges.iter().filter_map(|id| {
                let co = *coedges.get(id)?;
                let PCurve2D::Line { start, end, domain } = co.pcurve else {
                    return None;
                };
                (domain == UNIT && start[0] == end[0] && Meridian::of_use(start[0]) == Some(seam))
                    .then_some((co, start, end))
            });
            let (co, p, q) = choices
                .next()
                .ok_or_else(|| err("missing actual meridian on this tube chart"))?;
            let u = p[0];
            let forward = co.orientation == Orientation::Forward;
            let window = skin_on_chart(f)?.u;
            let s = if radius == 0 { 1. } else { -1. };
            let lower = u + s * c.a.min;
            let upper = u + s * c.a.max;
            let inside = |x| window.min < x && x < window.max;
            let (far, negative) = match (inside(lower), inside(upper)) {
                (true, false) => (lower, true),
                (false, true) => (upper, false),
                _ => return Err(err("aperture endpoint is not owned by this half-chart")),
            };
            let v = c.out.v;
            if choices.next().is_some()
                || (p[1], q[1]) != if forward { (v.min, v.max) } else { (v.max, v.min) }
            {
                return Err(err(
                    "tube chart did not retain its exact directed seam uses",
                ));
            }
            uses.push(Use {
                coedge: co.clone(),
                ring: ring.clone(),
                u,
                far,
                negative,
            });
        }
        let e = body
            .edges
            .iter()
            .find(|e| e.id == uses[0].coedge.edge)
            .ok_or_else(|| err("missing owned source seam rail"))?;
        let Curve3D::Line { start, end } = e.curve else {
            return Err(err("expected original straight tube seam master"));
        };
        let frame = c.out.f;
        let v = c.out.v;
        let radial = frame.origin + frame.x_axis * [c.out.r, c.inn.r][radius] + c.out.d * v.min;
        if uses[1].coedge.edge != e.id
            || e.domain != UNIT
            || end != start + c.out.d * (v.max - v.min)
            || end.distance(radial + c.out.d * (v.max - v.min)) > t
            || start.distance(radial) > t
            || vertices.get(&e.start) != Some(&start)
            || vertices.get(&e.end) != Some(&end)
            || uses[0].coedge.twin.as_ref() != Some(&uses[1].coedge.id)
            || uses[1].coedge.twin.as_ref() != Some(&uses[0].coedge.id)
            || uses[0].negative == uses[1].negative
        {
            return Err(err(
                "the intended chart seam must be one reciprocal source rail",
            ));
        }
        rails.push(Rail {
            edge: e.clone(),
            uses,
        });
    }
    let [outer_rail, inner_rail] = rails
        .try_into()
        .map_err(|_| err("missing two real tube seams"))?;
    Ok(Window {
        cut: c,
        outer: outer.clone(),
        inner: inner.clone(),
        rails: [outer_rail, inner_rail],
    })
}

#[derive(Clone)]
struct ArcSplit {
    negative: EdgeId,
    positive: EdgeId,
    vertex: VertexId,
    near_negative: VertexId,
    near_positive: VertexId,
}
impl ArcSplit {
    fn arc(&self, negative: bool) -> EdgeId {
        if negative {
            self.negative.clone()
        } else {
            self.positive.clone()
        }
    }
    fn far(&self, negative: bool) -> VertexId {
        if negative {
            self.near_negative.clone()
        } else {
            self.near_positive.clone()
        }
    }
}
fn arc_id(np: usize) -> EdgeId {
    EdgeId(tag(["e0-1", "e3-2", "e4-5", "e7-6"][np]))
}
fn positive_id(np: usize) -> EdgeId {
    EdgeId(aux(&format!("arc/{np}/positive")))
}

fn split_reveal(b: &mut BrepBodyV2, i: usize, c: Cut, rail: &Rail) -> R<ArcSplit> {
    let negative = arc_id(i);
    let positive = positive_id(i);
    let vertex = VertexId(aux(&format!("vertex/{i}")));
    let idx = b
        .edges
        .iter()
        .position(|e| e.id == negative)
        .ok_or_else(|| err("missing analytic aperture arc"))?;
    let old = b.edges[idx].clone();
    let Curve3D::Arc {
        frame,
        radius,
        angles,
    } = old.curve
    else {
        return Err(err("aperture master is not a circular arc"));
    };
    let right = rng(0., angles.max);
    let left = rng(angles.min, 0.);
    let Curve3D::Line { start, .. } = rail.edge.curve else {
        return Err(err("missing original seam master for the split vertex"));
    };
    // The rail starts at the retained interval's first station, but the
    // aperture station remains absolute on the original sweep chart.
    let datum = start - c.out.d * c.out.v.min;
    b.vertices.push(Vertex {
        id: vertex.clone(),
        position: datum + c.out.d * [c.h.min, c.h.max][i % 2],
    });
    let arc = |angles| Curve3D::Arc {
        frame,
        radius,
        angles,
    };
    b.edges[idx].end = vertex.clone();
    b.edges[idx].curve = arc(left);
    b.edges[idx].domain = left;
    b.edges.push(Edge {
        id: positive.clone(),
        start: vertex.clone(),
        end: old.end.clone(),
        curve: arc(right),
        domain: right,
    });
    let idx = b
        .coedges
        .iter()
        .position(|co| co.edge == negative)
        .ok_or_else(|| err("missing aperture reveal use"))?;
    let use_id = b.coedges[idx].id.clone();
    let PCurve2D::Arc {
        center,
        radius,
        reversed,
        ..
    } = b.coedges[idx].pcurve
    else {
        return Err(err("expected a circular reveal pcurve"));
    };
    let chart = |angles| PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    };
    b.coedges[idx].pcurve = chart(left);
    let extra = CoedgeId(aux(&format!("reveal/{i}/positive")));
    b.coedges.push(Coedge {
        id: extra.clone(),
        edge: positive.clone(),
        orientation: b.coedges[idx].orientation,
        twin: None,
        pcurve: chart(right),
    });
    let ring = b
        .loops
        .iter_mut()
        .find(|l| l.coedges.contains(&use_id))
        .ok_or_else(|| err("missing owner of split reveal arc"))?;
    let at = ring.coedges.iter().position(|id| *id == use_id).unwrap();
    let parts = if reversed {
        [extra, use_id]
    } else {
        [use_id, extra]
    };
    ring.coedges.splice(at..=at, parts);
    Ok(ArcSplit {
        negative,
        positive,
        vertex,
        near_negative: old.start,
        near_positive: old.end,
    })
}

fn split_rail(
    b: &mut BrepBodyV2,
    rail: &Rail,
    low: &ArcSplit,
    high: &ArcSplit,
    r: usize,
    h: ParameterRange,
    interval: ParameterRange,
) -> R<()> {
    let source = &rail.edge;
    let old = b
        .edges
        .iter()
        .position(|e| e.id == source.id)
        .ok_or_else(|| err("missing source seam edge"))?;
    let vertex = |id: &VertexId| {
        b.vertices
            .iter()
            .find(|v| &v.id == id)
            .map(|v| v.position)
            .ok_or_else(|| err("missing real seam split vertex"))
    };
    let lower_end = vertex(&low.vertex)?;
    let upper_start = vertex(&high.vertex)?;
    let start = vertex(&source.start)?;
    let end = vertex(&source.end)?;
    let upper = changed_rail(&source.id);
    b.edges[old].end = low.vertex.clone();
    b.edges[old].curve = Curve3D::Line {
        start,
        end: lower_end,
    };
    b.edges.push(Edge {
        id: upper.clone(),
        start: high.vertex.clone(),
        end: source.end.clone(),
        curve: Curve3D::Line {
            start: upper_start,
            end,
        },
        domain: UNIT,
    });
    for u in &rail.uses {
        let original = &u.coedge.id;
        let fwd = u.coedge.orientation == Orientation::Forward;
        let vertical = EdgeId(tag(match (r, u.negative) {
            (0, true) => "e0-3",
            (0, false) => "e1-2",
            (_, true) => "e4-7",
            (_, false) => "e5-6",
        }));
        let mut vertices = [
            source.start.clone(),
            low.vertex.clone(),
            low.far(u.negative),
            high.far(u.negative),
            high.vertex.clone(),
            source.end.clone(),
        ];
        let mut es = [
            source.id.clone(),
            low.arc(u.negative),
            vertical,
            high.arc(u.negative),
            upper.clone(),
        ];
        let mut uv = [
            [u.u, interval.min],
            [u.u, h.min],
            [u.far, h.min],
            [u.far, h.max],
            [u.u, h.max],
            [u.u, interval.max],
        ];
        let mut ids = [
            original.clone(),
            CoedgeId(aux(&format!("use/{}/lower-arc", original.0))),
            CoedgeId(aux(&format!("use/{}/jamb", original.0))),
            CoedgeId(aux(&format!("use/{}/upper-arc", original.0))),
            upper_use(original),
        ];
        if !fwd {
            vertices.reverse();
            es.reverse();
            uv.reverse();
            ids.reverse();
        }
        for k in 0..5 {
            let e = b
                .edges
                .iter()
                .find(|e| e.id == es[k])
                .ok_or_else(|| err("missing owned notch edge"))?;
            let orientation = if e.start == vertices[k] && e.end == vertices[k + 1] {
                Orientation::Forward
            } else if e.end == vertices[k] && e.start == vertices[k + 1] {
                Orientation::Reversed
            } else {
                return Err(err("seam notch uses do not meet the same master vertices"));
            };
            let co = Coedge {
                id: ids[k].clone(),
                edge: e.id.clone(),
                orientation,
                twin: None,
                pcurve: linuv(uv[k], uv[k + 1]),
            };
            if &co.id == original {
                *b.coedges
                    .iter_mut()
                    .find(|x| &x.id == original)
                    .ok_or_else(|| err("missing original rail use"))? = co;
            } else {
                b.coedges.push(co);
            }
        }
        let ring = b
            .loops
            .iter_mut()
            .find(|r| r.id == u.ring)
            .ok_or_else(|| err("missing owned wall ring"))?;
        let pos = ring
            .coedges
            .iter()
            .position(|x| x == original)
            .ok_or_else(|| err("missing ring seam use"))?;
        ring.coedges.splice(pos..=pos, ids);
    }
    Ok(())
}

fn twins(b: &mut BrepBodyV2) -> R<()> {
    let mut pairs = BTreeMap::<EdgeId, Vec<usize>>::new();
    for (i, c) in b.coedges.iter().enumerate() {
        pairs.entry(c.edge.clone()).or_default().push(i);
    }
    if pairs.len() != b.edges.len() {
        return Err(err("orphan seam aperture edge"));
    }
    for members in pairs.into_values() {
        let [a, z] = members.as_slice() else {
            return Err(err("seam aperture edge does not have two owners"));
        };
        if b.coedges[*a].orientation == b.coedges[*z].orientation {
            return Err(err("same-sense seam aperture twins"));
        }
        b.coedges[*a].twin = Some(b.coedges[*z].id.clone());
        b.coedges[*z].twin = Some(b.coedges[*a].id.clone());
    }
    Ok(())
}

fn build_seam(src: &BrepBodyV2, w: &Window) -> R<BrepBodyV2> {
    // Reuse the exact curved-opening corners and four analytic reveals,
    // then replace its temporary holes with the actual seam ownership.
    let mut b = build(src, &w.outer, &w.inner, w.cut)?;
    let fake: BTreeSet<_> = ["outer", "inner"]
        .into_iter()
        .map(|n| LoopId(tag(n)))
        .collect();
    let coedges: BTreeSet<_> = b
        .loops
        .iter()
        .filter(|l| fake.contains(&l.id))
        .flat_map(|l| l.coedges.iter().cloned())
        .collect();
    b.loops.retain(|l| !fake.contains(&l.id));
    b.coedges.retain(|c| !coedges.contains(&c.id));
    for f in &mut b.faces {
        f.inner_loops.retain(|l| !fake.contains(l));
    }
    let ol = split_reveal(&mut b, 0, w.cut, &w.rails[0])?;
    let oh = split_reveal(&mut b, 1, w.cut, &w.rails[0])?;
    let il = split_reveal(&mut b, 2, w.cut, &w.rails[1])?;
    let ih = split_reveal(&mut b, 3, w.cut, &w.rails[1])?;
    split_rail(&mut b, &w.rails[0], &ol, &oh, 0, w.cut.h, w.cut.out.v)?;
    split_rail(&mut b, &w.rails[1], &il, &ih, 1, w.cut.h, w.cut.out.v)?;
    twins(&mut b)?;
    Ok(b)
}

pub(super) fn opening(
    src: &BrepBodyV2,
    outer: &FaceId,
    inner: &FaceId,
    a: ParameterRange,
    h: ParameterRange,
    t: f64,
) -> R<BooleanResultV2> {
    let w = admit(src, outer, inner, a, h, t)?;
    let b = build_seam(src, &w)?;
    validate::validate(&b, t)?;
    let original = refs(src);
    let before: BTreeSet<_> = original.iter().map(|r| r.entity.clone()).collect();
    let qualify = |entity| TopologyRef {
        body: src.id.clone(),
        entity,
    };
    let mut split = BTreeMap::new();
    for rail in &w.rails {
        let id = &rail.edge.id;
        split.insert(
            TopologyId::Edge(id.clone()),
            TopologyId::Edge(changed_rail(id)),
        );
        for use_ in &rail.uses {
            let id = &use_.coedge.id;
            split.insert(
                TopologyId::Coedge(id.clone()),
                TopologyId::Coedge(upper_use(id)),
            );
        }
    }
    let split_children: BTreeSet<_> = split.values().cloned().collect();
    let mut evolution = TopologyEvolution::default();
    for previous in original {
        if let Some(second) = split.get(&previous.entity) {
            evolution.split.push(SplitTopology {
                from: previous.clone(),
                into: vec![previous, qualify(second.clone())],
            });
        } else {
            evolution.preserved.push(PreservedTopology {
                from: previous.clone(),
                to: previous,
            });
        }
    }
    evolution.created = refs(&b)
        .into_iter()
        .filter(|r| !before.contains(&r.entity) && !split_children.contains(&r.entity))
        .collect();
    Ok(BooleanResultV2 {
        bodies: vec![b],
        evolution,
    })
}

/// Recover the original tube from the retained endpoints/rims and replay
/// the complete seam surgery; an ID prefix only dispatches this proof.
pub(super) fn restore(b: &BrepBodyV2, t: f64) -> R<(BrepBodyV2, Cut)> {
    let (src, window, _) = restore_owned(b, t)?;
    Ok((src, window.cut))
}

fn restore_owned(b: &BrepBodyV2, t: f64) -> R<(BrepBodyV2, Window, Meridian)> {
    if !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer) {
        return Err(err("expected one closed seam-window solid"));
    }
    let edge = |id: &EdgeId| {
        b.edges
            .iter()
            .find(|e| &e.id == id)
            .ok_or_else(|| err("missing original window master"))
    };
    let coedge = |id: &CoedgeId| {
        b.coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| err("missing original window use"))
    };
    let angle = |id: EdgeId| -> R<ParameterRange> {
        match edge(&id)?.curve {
            Curve3D::Arc { angles, .. } => Ok(angles),
            _ => Err(err("missing authored finite window arc")),
        }
    };
    let a = rng(angle(arc_id(0))?.min, angle(positive_id(0))?.max);
    let mut src = b.clone();
    let v = b.faces.iter().find_map(|f| skin_on_chart(f).ok().map(|s| s.v))
        .ok_or_else(|| err("missing original restricted sleeve chart"))?;
    let mut h = None;
    let mut seam = None;
    let repairs = b
        .edges
        .iter()
        .filter_map(|e| {
            e.id.0
                .strip_prefix("radial-seam/rail/")
                .map(|old| (EdgeId(old.into()), e))
        })
        .collect::<Vec<_>>();
    if repairs.len() != 2 {
        return Err(err("missing two split source seam rails"));
    }
    for (id, upper) in repairs {
        let lower = edge(&id)?;
        let (Curve3D::Line { start, .. }, Curve3D::Line { end, .. }) = (&lower.curve, &upper.curve)
        else {
            return Err(err("not a split original straight seam"));
        };
        let target = src
            .edges
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| err("missing original seam in source"))?;
        target.end = upper.end.clone();
        target.curve = Curve3D::Line {
            start: *start,
            end: *end,
        };
        target.domain = UNIT;
        for old in src.coedges.iter_mut().filter(|c| c.edge == id) {
            let up = coedge(&upper_use(&old.id))?;
            let (
                PCurve2D::Line {
                    start: p, end: q, ..
                },
                PCurve2D::Line {
                    start: s, end: e, ..
                },
            ) = (&old.pcurve, &up.pcurve)
            else {
                return Err(err("missing directed seam interval"));
            };
            let interval = rng(p[1].max(q[1]), s[1].min(e[1]));
            if h.replace(interval).is_some_and(|other| other != interval) {
                return Err(err("seam window height is not shared across the charts"));
            }
            let u = p[0];
            let datum = Meridian::of_use(u).ok_or_else(|| err("missing original tube meridian"))?;
            if seam.replace(datum).is_some_and(|other| other != datum) {
                return Err(err("source rails belong to different tube meridians"));
            }
            let reverse = old.orientation == Orientation::Reversed;
            old.pcurve = if reverse {
                linuv([u, v.max], [u, v.min])
            } else {
                linuv([u, v.min], [u, v.max])
            };
        }
    }
    src.shells[0].faces.retain(|id| !generated(&id.0));
    src.faces.retain(|x| !generated(&x.id.0));
    src.vertices.retain(|x| !generated(&x.id.0));
    src.edges.retain(|x| !generated(&x.id.0));
    src.coedges.retain(|x| !generated(&x.id.0));
    src.loops.retain(|x| !generated(&x.id.0));
    for ring in &mut src.loops {
        ring.coedges.retain(|id| !generated(&id.0));
    }
    validate::validate(&src, t)?;
    let mut skins = src
        .faces
        .iter()
        .filter_map(|f| skin_on_chart(f).ok().map(|s| (&f.id, s.r)))
        .collect::<Vec<_>>();
    skins.sort_by(|a, b| a.1.total_cmp(&b.1));
    let outer = skins
        .last()
        .ok_or_else(|| err("missing exterior tube wall"))?
        .0;
    let inner = skins
        .first()
        .ok_or_else(|| err("missing interior tube wall"))?
        .0;
    let meridian = seam.ok_or_else(|| err("missing original tube meridian"))?;
    let w = admit_reduced(
        &src,
        outer,
        inner,
        meridian,
        a,
        h.ok_or_else(|| err("missing seam window height"))?,
        t,
    )?;
    let mut expected = build_seam(&src, &w)?;
    let mut actual = b.clone();
    for body in [&mut expected, &mut actual] {
        body.shells[0].faces.sort();
        macro_rules! sort {
            ($f:ident) => {
                body.$f.sort_by(|x, y| x.id.cmp(&y.id))
            };
        }
        sort!(faces);
        sort!(vertices);
        sort!(edges);
        sort!(coedges);
        sort!(loops);
    }
    if expected != actual {
        return Err(err(
            "seam opening does not reproduce its real finite tube boundaries",
        ));
    }
    Ok((src, w, meridian))
}

/// Certified tube support is the untrimmed rational/analytic arc sweep;
/// the material stock and its aperture each occupy a bounded axial subchart.
fn z_levels(c: Cut) -> R<(ParameterRange, ParameterRange)> {
    use crate::brep::v2::section_sweep::exact_mul;
    if c.out.f.origin != Vec3::zero()
        || c.out.f.normal != Vec3::unit_z()
        || c.out.d != Vec3::new(0., 0., c.height)
    {
        return Err(err("axial slab requires a common Cartesian tube support frame"));
    }
    let z = |v| exact_mul(c.height, v)
        .ok_or_else(|| err("tube station height is not exactly representable"));
    Ok((rng(z(c.out.v.min)?, z(c.out.v.max)?), rng(z(c.h.min)?, z(c.h.max)?)))
}

pub(in crate::brep::v2::boolean) fn tube_span(b: &BrepBodyV2, t: f64) -> R<(f64, ParameterRange, ParameterRange)> {
    let (_, w, _) = restore_owned(b, t)?;
    let (active, removed) = z_levels(w.cut)?;
    Ok((w.cut.out.r, active, removed))
}

/// Crop the *original* analytic tube on a station outside its opening,
/// retaining the original arc frames and velocity. The post-cut chart
/// interval is a subinterval of the same support, never a rounded
/// normalization by the new length (e.g. 1/7 after a 1 m trim of 8 m).
pub(in crate::brep::v2::boolean) fn sliced_tube(
    stock: &BrepBodyV2, z: f64, keep_lower: bool, t: f64,
) -> R<BrepBodyV2> {
    let (mut src, w, meridian) = restore_owned(stock, t)?;
    let c = w.cut;
    let (active, _) = z_levels(c)?;
    if !(active.min < z && z < active.max) {
        return Err(err("tube cut station is outside its material support"));
    }
    let v = crate::brep::v2::section_sweep::exact_div(z, c.height)
        .ok_or_else(|| err("cut station is not exactly representable in the original sweep chart"))?;
    if (c.h.min..=c.h.max).contains(&v) {
        return Err(err("axial plane meets the aperture and needs a trimmed annular section"));
    }
    let keep_aperture = if keep_lower { v > c.h.max } else { v < c.h.min };
    let (old_v, old_z) = if keep_lower { (c.out.v.max, active.max) } else { (c.out.v.min, active.min) };
    let mut walls = BTreeSet::new();
    let mut caps = 0;
    for f in &mut src.faces {
        match &mut f.surface {
            Surface3D::Plane { frame } if frame.origin.z == old_z => {
                frame.origin.z = z;
                caps += 1;
            }
            Surface3D::ExtrudedSurface { .. } => {
                if keep_lower { f.domain.v.max = v; } else { f.domain.v.min = v; }
                walls.insert(f.outer_loop.clone().ok_or_else(|| err("missing tube wall loop"))?);
            }
            _ => {}
        }
    }
    if caps != 1 || walls.len() != 4 { return Err(err("ambiguous annular cap or sleeve owners")); }
    let wall_uses: BTreeSet<_> = src.loops.iter().filter(|l| walls.contains(&l.id))
        .flat_map(|l| l.coedges.iter().cloned()).collect();
    for row in src.coedges.iter_mut().filter(|row| wall_uses.contains(&row.id)) {
        let PCurve2D::Line { start, end, .. } = &mut row.pcurve else {
            return Err(err("cropped natural sleeve pcurves must be linear"));
        };
        if start[1] == old_v { start[1] = v; }
        if end[1] == old_v { end[1] = v; }
    }
    let mut points = 0;
    for p in &mut src.vertices {
        if p.position.z == old_z { p.position.z = z; points += 1; }
    }
    if points != 4 { return Err(err("annular cut needs four authored semicircle anchors")); }
    let crop = |p: &mut Vec3| { if p.z == old_z { p.z = z; } };
    for e in &mut src.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => { crop(start); crop(end); }
            Curve3D::Arc { frame, .. } => crop(&mut frame.origin),
            _ => return Err(err("cropped tube requires original straight rails and circular rims")),
        }
    }
    validate::validate(&src, t)?;
    if keep_aperture {
        let admitted = admit_reduced(&src, &w.outer, &w.inner, meridian, c.a, c.h, t)?;
        let opened = build_seam(&src, &admitted)?;
        validate::validate(&opened, t)?;
        Ok(opened)
    } else {
        Ok(src)
    }
}

/// The native body already passed the seam certificate. Extract its actual
/// three UV rectangles outside the notch for the arc display renderer.
pub(super) fn cells(b: &BrepBodyV2, f: &Face) -> R<Vec<SurfaceDomain>> {
    let lid = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| err("missing seam display boundary"))?;
    let ring = b
        .loops
        .iter()
        .find(|l| &l.id == lid)
        .ok_or_else(|| err("missing seam display loop"))?;
    let mut corner = None;
    let mut lower = f64::INFINITY;
    let mut upper = f64::NEG_INFINITY;
    for id in &ring.coedges {
        let c = b
            .coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| err("missing seam display use"))?;
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(err("seam display trim is not a UV line"));
        };
        if start[1] == end[1] && f.domain.v.min < start[1] && start[1] < f.domain.v.max {
            let (u, far) = if start[0] == f.domain.u.min || start[0] == f.domain.u.max {
                (start[0], end[0])
            } else {
                (end[0], start[0])
            };
            if corner.replace((u, far)).is_some_and(|old| old != (u, far)) {
                return Err(err("seam display notch has different angular endpoints"));
            }
            lower = lower.min(start[1]);
            upper = upper.max(start[1]);
        }
    }
    let (u, far) = corner.ok_or_else(|| err("missing real seam notch in chart"))?;
    let full = f.domain.u;
    let middle = if u == full.min {
        rng(far, full.max)
    } else {
        rng(full.min, far)
    };
    Ok(vec![
        SurfaceDomain {
            u: full,
            v: rng(f.domain.v.min, lower),
        },
        SurfaceDomain {
            u: middle,
            v: rng(lower, upper),
        },
        SurfaceDomain {
            u: full,
            v: rng(upper, f.domain.v.max),
        },
    ])
}
