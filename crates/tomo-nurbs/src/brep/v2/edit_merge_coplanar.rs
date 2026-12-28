//! Remove only paired internal coedges of connected, co-oriented *exact*
//! planar faces. Boundary curves and vertex/edge IDs are never re-fitted.
//! The accumulator integrates all source contours, including holes, in the
//! survivor's UV chart; the identical signed area must survive the rewrite.
use crate::brep::v2::{projection::Dyadic as D, *};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use tomo_geom::{Plane, Vec3};
type R<T> = Result<T, BrepV2Error>;
const OP: &str = "merge_all_coplanar_faces";
fn fail(s: &str) -> BrepV2Error {
    edit::unsupported(OP, s)
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn projection(p: Vec3, o: Vec3, a: Vec3) -> R<D> {
    let mut v = D::ZERO;
    for ((p, o), a) in xyz(p).into_iter().zip(xyz(o)).zip(xyz(a)) {
        if a != 0. {
            v = v.add(D::from_f64(p)?.sub(D::from_f64(o)?)?.mul(D::from_f64(a)?)?)?;
        }
    }
    Ok(v)
}
fn support(f: &Face) -> Option<(Plane, Vec3)> {
    let Surface3D::Plane { frame } = f.surface else {
        return None;
    };
    Some((
        frame,
        if f.orientation == Orientation::Forward {
            frame.normal
        } else {
            -frame.normal
        },
    ))
}
fn same_support(f: &Face, g: &Face) -> R<bool> {
    let (Some((a, n)), Some((b, m))) = (support(f), support(g)) else {
        return Ok(false);
    };
    Ok(n == m && (a.origin == b.origin || projection(b.origin, a.origin, n)?.significand == 0))
}
fn determinant(a: [f64; 2], b: [f64; 2]) -> R<D> {
    D::from_f64(a[0])?
        .mul(D::from_f64(b[1])?)?
        .sub(D::from_f64(a[1])?.mul(D::from_f64(b[0])?)?)
}
struct Links {
    uses: Map<CoedgeId, usize>,
    edges: Map<EdgeId, usize>,
    loops: Map<LoopId, usize>,
    vertex: Map<VertexId, usize>,
    owner: Vec<usize>,
    shell: Map<FaceId, usize>,
}
impl Links {
    fn new(b: &BrepBodyV2) -> Self {
        macro_rules! idx {
            ($f:ident) => {
                b.$f.iter()
                    .enumerate()
                    .map(|(i, x)| (x.id.clone(), i))
                    .collect()
            };
        }
        let uses: Map<_, _> = idx!(coedges);
        let loops: Map<_, _> = idx!(loops);
        let mut owner = vec![0; b.coedges.len()];
        for (i, f) in b.faces.iter().enumerate() {
            for l in f.outer_loop.iter().chain(&f.inner_loops) {
                for u in &b.loops[loops[l]].coedges {
                    owner[uses[u]] = i;
                }
            }
        }
        Self {
            uses,
            edges: idx!(edges),
            loops,
            vertex: idx!(vertices),
            owner,
            shell: b
                .shells
                .iter()
                .enumerate()
                .flat_map(|(i, s)| s.faces.iter().cloned().map(move |f| (f, i)))
                .collect(),
        }
    }
    fn ends<'a>(&self, b: &'a BrepBodyV2, i: usize) -> (&'a VertexId, &'a VertexId) {
        let c = &b.coedges[i];
        let e = &b.edges[self.edges[&c.edge]];
        if c.orientation == Orientation::Forward {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        }
    }
}
/// For different charts prove every coordinate of the transferred PCurve
/// lifts to precisely the same point. In an identical chart no projection
/// is necessary; do not round or reconstruct the old trim.
fn uv_pair(
    b: &BrepBodyV2,
    k: &Links,
    i: usize,
    chart: Plane,
) -> R<([f64; 2], [f64; 2], ParameterRange)> {
    let c = &b.coedges[i];
    let e = &b.edges[k.edges[&c.edge]];
    let (Curve3D::Line { .. }, PCurve2D::Line { start, end, domain }) = (&e.curve, &c.pcurve)
    else {
        return Err(fail(
            "nonlinear trims on merge region need an independent proof",
        ));
    };
    let old = support(&b.faces[k.owner[i]])
        .ok_or_else(|| fail("nonplanar group"))?
        .0;
    if chart == old {
        return Ok((*start, *end, *domain));
    }
    let transfer = |uv: [f64; 2], id: &VertexId| -> R<[f64; 2]> {
        let p = b.vertices[k.vertex[id]].position;
        let dest = [
            projection(p, chart.origin, chart.x_axis)?.to_f64()?,
            projection(p, chart.origin, chart.y_axis)?.to_f64()?,
        ];
        for (frame, uv) in [(old, uv), (chart, dest)] {
            for j in 0..3 {
                if D::from_f64(xyz(frame.origin)[j])?
                    .add(D::from_f64(uv[0])?.mul(D::from_f64(xyz(frame.x_axis)[j])?)?)?
                    .add(D::from_f64(uv[1])?.mul(D::from_f64(xyz(frame.y_axis)[j])?)?)?
                    .sub(D::from_f64(xyz(p)[j])?)?
                    .significand
                    != 0
                {
                    return Err(fail("chart change cannot preserve exact boundary point"));
                }
            }
        }
        Ok(dest)
    };
    let (a, z) = k.ends(b, i);
    Ok((transfer(*start, a)?, transfer(*end, z)?, *domain))
}
struct Acc {
    removed_uses: Set<CoedgeId>,
    removed_faces: Set<FaceId>,
    removed_loops: Set<LoopId>,
    removed_edges: Set<EdgeId>,
    merged: Vec<MergedTopology>,
}
// Integrate each oriented trim in one common plane. Inner loops subtract.
// A local erasure preserves the dominant face's identity, chart and paint.
fn dominant_face(src: &BrepBodyV2, k: &Links, fs: &Set<usize>, first: usize) -> R<usize> {
    let chart = support(&src.faces[first]).unwrap().0;
    let mut best = first;
    let mut largest = D::ZERO;
    for &i in fs {
        let f = &src.faces[i];
        let mut area = D::ZERO;
        for lid in f.outer_loop.iter().chain(&f.inner_loops) {
            for cid in &src.loops[k.loops[lid]].coedges {
                let (a, b, _) = uv_pair(src, k, k.uses[cid], chart)?;
                area = area.add(determinant(a, b)?)?;
            }
        }
        if area.significand < 0 {
            area = D::ZERO.sub(area)?;
        }
        let delta = area.sub(largest)?.significand;
        if delta > 0 || (delta == 0 && f.id < src.faces[best].id) {
            largest = area;
            best = i;
        }
    }
    Ok(best)
}

fn group(
    src: &BrepBodyV2,
    out: &mut BrepBodyV2,
    k: &Links,
    fs: &Set<usize>,
    acc: &mut Acc,
    local: bool,
) -> R<()> {
    let first = *fs.first().ok_or_else(|| fail("empty group"))?;
    let seed = if local { dominant_face(src, k, fs, first)? } else { first };
    let survivor = &src.faces[seed];
    let chart = support(survivor)
        .ok_or_else(|| fail("nonplanar survivor"))?
        .0;
    let mut boundary = Set::new();
    let mut starts = Map::new();
    let mut old = vec![];
    let mut total = D::ZERO;
    if fs.len() > 2048 {
        return Err(fail("coplanar component face budget exceeded"));
    }
    for &fi in fs {
        let face = &src.faces[fi];
        if fi != seed {
            acc.removed_faces.insert(face.id.clone());
        }
        for lid in face.outer_loop.iter().chain(&face.inner_loops) {
            let li = k.loops[lid];
            old.push(li);
            for cid in &src.loops[li].coedges {
                let i = k.uses[cid];
                let c = &src.coedges[i];
                let (a, z, domain) = uv_pair(src, k, i, chart)?;
                total = total.add(determinant(a, z)?)?;
                if let Some(peer) = c
                    .twin
                    .as_ref()
                    .map(|t| k.uses[t])
                    .filter(|&p| fs.contains(&k.owner[p]))
                {
                    let (p, q, _) = uv_pair(src, k, peer, chart)?;
                    if a != q || z != p {
                        return Err(fail(
                            "twin trims are not exactly coincident in the survivor chart",
                        ));
                    }
                    acc.removed_uses.insert(cid.clone());
                    acc.removed_edges.insert(c.edge.clone());
                    continue;
                }
                let (v, _) = k.ends(src, i);
                if starts.insert(v.clone(), i).is_some() {
                    return Err(fail("pinched or branched boundary after removing seams"));
                }
                out.coedges[i].pcurve = PCurve2D::Line {
                    start: a,
                    end: z,
                    domain,
                };
                boundary.insert(i);
            }
        }
    }
    let mut rings = vec![];
    let mut summed = D::ZERO;
    while let Some(&first) = boundary.first() {
        let mut ring = vec![];
        let mut i = first;
        let mut area = D::ZERO;
        loop {
            if !boundary.remove(&i) {
                return Err(fail("boundary cycle is not simple"));
            }
            let PCurve2D::Line { start, end, .. } = out.coedges[i].pcurve else {
                return Err(fail("nonlinear result"));
            };
            area = area.add(determinant(start, end)?)?;
            let f = &mut out.faces[seed];
            for uv in [start, end] {
                f.domain.u.min = f.domain.u.min.min(uv[0]);
                f.domain.u.max = f.domain.u.max.max(uv[0]);
                f.domain.v.min = f.domain.v.min.min(uv[1]);
                f.domain.v.max = f.domain.v.max.max(uv[1]);
            }
            ring.push(src.coedges[i].id.clone());
            let (_, to) = k.ends(src, i);
            i = *starts.get(to).ok_or_else(|| fail("open merged contour"))?;
            if i == first {
                break;
            }
        }
        if ring.len() < 3 || area.significand == 0 {
            return Err(fail("degenerate result ring"));
        }
        summed = summed.add(area)?;
        let exterior = (area.significand > 0) == (survivor.orientation == Orientation::Forward);
        rings.push((exterior, ring));
    }
    if total.sub(summed)?.significand != 0 {
        return Err(fail("signed trim area changed across coincident seams"));
    }
    if rings.iter().filter(|x| x.0).count() != 1 {
        return Err(fail("expected one exterior and disjoint holes"));
    }
    // Each coedge previously belonged to exactly one source loop. Index its
    // ownership once; a many-hole region must not search every older contour
    // for every surviving edge.
    let owner = old
        .iter()
        .flat_map(|&li| src.loops[li].coedges.iter().map(move |c| (c, li)))
        .collect::<Map<_, _>>();
    let mut free = old.iter().copied().collect::<Set<_>>();
    let mut assigned = vec![None; rings.len()];
    for (r, (_, cs)) in rings.iter().enumerate() {
        let li = owner[&cs[0]];
        if src.loops[li].coedges.len() == cs.len() && cs.iter().all(|c| owner[c] == li) {
            assigned[r] = Some(li);
            free.remove(&li);
        }
    }
    let mut inner = vec![];
    for (ri, (exterior, mut cs)) in rings.into_iter().enumerate() {
        let li = if let Some(i) = assigned[ri] {
            i
        } else {
            let li = cs
                .iter()
                .map(|c| owner[c])
                .filter(|i| free.contains(i))
                .min()
                .or_else(|| free.first().copied())
                .ok_or_else(|| fail("no stable loop slot for new contour"))?;
            free.remove(&li);
            li
        };
        let was = &src.loops[li];
        let lid = was.id.clone();
        let positions = cs
            .iter()
            .enumerate()
            .map(|(i, c)| (c, i))
            .collect::<Map<_, _>>();
        let first = was.coedges.iter().find_map(|c| positions.get(c).copied());
        if let Some(i) = first {
            cs.rotate_left(i);
        }
        out.loops[li].coedges = cs;
        if exterior {
            out.faces[seed].outer_loop = Some(lid);
        } else {
            inner.push(lid);
        }
    }
    out.faces[seed].inner_loops = inner;
    for i in free {
        acc.removed_loops.insert(src.loops[i].id.clone());
    }
    let q = |i: usize| TopologyRef {
        body: src.id.clone(),
        entity: TopologyId::Face(src.faces[i].id.clone()),
    };
    acc.merged.push(MergedTopology {
        from: fs.iter().copied().map(q).collect(),
        into: q(seed),
    });
    Ok(())
}
pub(super) fn merge(b: &BrepBodyV2, t: f64) -> R<Option<edit::EditedBody>> {
    merge_at(b,t,None)
}

pub(super) fn merge_at(b:&BrepBodyV2,t:f64,edge:Option<&EdgeId>)->R<Option<edit::EditedBody>>{
    validate::validate(b, t)?;
    let k = Links::new(b);
    let mut adj = vec![Set::new(); b.faces.len()];
    for (i, c) in b.coedges.iter().enumerate() {
        if edge.is_some_and(|id| id != &c.edge) {continue;}
        let Some(j) = c.twin.as_ref().map(|u| k.uses[u]) else {
            continue;
        };
        let (a, z) = (k.owner[i], k.owner[j]);
        if i < j
            && a != z
            && k.shell[&b.faces[a].id] == k.shell[&b.faces[z].id]
            && same_support(&b.faces[a], &b.faces[z])?
        {
            adj[a].insert(z);
            adj[z].insert(a);
        }
    }
    if adj.iter().all(Set::is_empty) {
        return Ok(None);
    }
    let mut out = b.clone();
    let mut seen = Set::new();
    let mut acc = Acc {
        removed_faces: Set::new(),
        removed_loops: Set::new(),
        removed_uses: Set::new(),
        removed_edges: Set::new(),
        merged: vec![],
    };
    for i in 0..adj.len() {
        if adj[i].is_empty() || seen.contains(&i) {
            continue;
        }
        let mut stack = vec![i];
        let mut fs = Set::new();
        while let Some(j) = stack.pop() {
            if seen.insert(j) {
                fs.insert(j);
                stack.extend(adj[j].iter().copied());
            }
        }
        group(b, &mut out, &k, &fs, &mut acc, edge.is_some())?;
    }
    out.faces.retain(|x| !acc.removed_faces.contains(&x.id));
    for s in &mut out.shells {
        s.faces.retain(|x| !acc.removed_faces.contains(x));
    }
    out.loops.retain(|x| !acc.removed_loops.contains(&x.id));
    out.coedges.retain(|x| !acc.removed_uses.contains(&x.id));
    out.edges.retain(|x| !acc.removed_edges.contains(&x.id));
    let used = out
        .edges
        .iter()
        .flat_map(|e| [&e.start, &e.end])
        .collect::<Set<_>>();
    out.vertices.retain(|v| used.contains(&v.id));
    validate::validate(&out, t)?; // topology, orientability, embedded boundary, hole containment
    if b.shells.iter().all(|s| s.kind != ShellKind::Open) {
        let a = measure::measure_with_tolerance(b, t)?;
        let z = measure::measure_with_tolerance(&out, t)?;
        for (before, after) in [(a.volume, z.volume), (a.area, z.area)] {
            if !before.is_finite()
                || !after.is_finite()
                || (before - after).abs() > 128. * f64::EPSILON * before.abs().max(after.abs())
            {
                return Err(fail(
                    "certified closed-shell mass changed after seam removal",
                ));
            }
        }
    }
    let remain = edit::same_ids(&out)
        .preserved
        .into_iter()
        .map(|r| r.from.entity)
        .collect::<Set<_>>();
    let merged = acc
        .merged
        .iter()
        .flat_map(|m| m.from.iter().map(|r| r.entity.clone()))
        .collect::<Set<_>>();
    let mut evolution = TopologyEvolution {
        merged: acc.merged,
        ..Default::default()
    };
    for r in edit::same_ids(b).preserved {
        if !merged.contains(&r.from.entity) {
            if remain.contains(&r.from.entity) {
                evolution.preserved.push(r)
            } else {
                evolution.deleted.push(r.from)
            }
        }
    }
    Ok(Some(edit::EditedBody {
        body: out,
        evolution,
    }))
}
