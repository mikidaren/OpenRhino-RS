//! Persistent native SubD control cage. Body topology indexes the cage, not
//! the triangles used to show its limit. Bilinear face charts are control
//! charts only; all physical evaluation dispatches by the SubD schema.
use super::{measure::MassProperties, tessellate::BodyDisplay, *};
use crate::{ControlPoint, NurbsSurface};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tomo_geom::{BoundingBox, Vec3};
use tomo_subd::{edge_key, SubDMesh};

type R<T> = Result<T, BrepV2Error>;
type Key = (usize, usize);
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const UV: [[f64; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "SubD cage",
        reason: reason.into(),
    }
}
fn finite(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.is_finite())
}
pub fn candidate(body: &BrepBodyV2) -> bool {
    matches!(&body.schema, BrepSchemaV2::SubD(_))
}

struct CageTopology {
    edges: BTreeMap<Key, Vec<(usize, usize, usize)>>,
    stars: Vec<Vec<(usize, usize, usize)>>,
    closed: bool,
}

fn topology(cage: &SubDMesh) -> R<CageTopology> {
    if cage.vertices.is_empty()
        || cage.faces.is_empty()
        || cage.reflect_plane.is_some()
        || cage.vertices.iter().any(|p| !finite(*p))
    {
        return Err(invalid("missing or non-finite explicit cage"));
    }
    let mut edges = BTreeMap::<Key, Vec<(usize, usize, usize)>>::new();
    let mut stars = vec![vec![]; cage.vertices.len()];
    for (fi, q) in cage.faces.iter().enumerate() {
        if q.len() != 4
            || q.iter().any(|&v| v >= cage.vertices.len())
            || q.iter().copied().collect::<BTreeSet<_>>().len() != 4
        {
            return Err(invalid("each control face requires four distinct vertices"));
        }
        let a = cage.vertices[q[0]];
        let area = (cage.vertices[q[1]] - a)
            .cross(cage.vertices[q[2]] - a)
            .length()
            + (cage.vertices[q[2]] - a)
                .cross(cage.vertices[q[3]] - a)
                .length();
        if !area.is_finite() || area <= 0. {
            return Err(invalid("collapsed control face"));
        }
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            if cage.vertices[a] == cage.vertices[b] {
                return Err(invalid("collapsed control edge"));
            }
            edges.entry(edge_key(a, b)).or_default().push((fi, i, a));
            stars[a].push((q[(i + 3) % 4], b, q[(i + 2) % 4]));
        }
    }
    for (&(a, b), uses) in &edges {
        if uses.len() > 2 || uses.len() == 2 && uses[0].2 == uses[1].2 {
            return Err(invalid(format!(
                "nonmanifold or unoriented control edge {a}-{b}"
            )));
        }
    }
    for fan in &stars {
        if fan.is_empty() {
            return Err(invalid("unused cage vertex"));
        }
        let mut link = BTreeMap::<usize, Vec<usize>>::new();
        for &(a, b, _) in fan {
            link.entry(a).or_default().push(b);
            link.entry(b).or_default().push(a);
        }
        let leaves = link.values().filter(|n| n.len() == 1).count();
        if ![0, 2].contains(&leaves) || link.values().any(|n| n.len() > 2) {
            return Err(invalid("control vertex is not an oriented manifold fan"));
        }
        let mut seen = BTreeSet::new();
        let mut work = vec![*link.keys().next().unwrap()];
        while let Some(v) = work.pop() {
            if seen.insert(v) {
                work.extend(&link[&v]);
            }
        }
        if seen.len() != link.len() {
            return Err(invalid("disconnected control vertex fan"));
        }
    }
    for (&(a, b), &s) in &cage.creases {
        if a >= b || !edges.contains_key(&(a, b)) || !s.is_finite() || !(0.0..=1.0).contains(&s) {
            return Err(invalid("crease must be on a native edge with weight 0..1"));
        }
    }
    // One native shell owns the whole connected cage. Disconnected cages
    // must be separate model objects rather than an ambiguous closed shell.
    let mut adjacency = vec![vec![]; cage.faces.len()];
    for uses in edges.values() {
        if let [a, b] = uses.as_slice() {
            adjacency[a.0].push(b.0);
            adjacency[b.0].push(a.0);
        }
    }
    let mut seen = BTreeSet::new();
    let mut work = vec![0];
    while let Some(f) = work.pop() {
        if seen.insert(f) {
            work.extend(&adjacency[f]);
        }
    }
    if seen.len() != cage.faces.len() {
        return Err(invalid("disconnected cage shells must be separate objects"));
    }
    let closed = edges.values().all(|u| u.len() == 2);
    Ok(CageTopology {
        edges,
        stars,
        closed,
    })
}

fn chart(cage: &SubDMesh, q: &[usize]) -> R<Surface3D> {
    let poles = [q[0], q[3], q[1], q[2]]
        .into_iter()
        .map(|i| ControlPoint::unweighted(cage.vertices[i]))
        .collect();
    Ok(Surface3D::NurbsSurface {
        surface: NurbsSurface::new(
            1,
            1,
            vec![0., 0., 1., 1.],
            vec![0., 0., 1., 1.],
            2,
            2,
            poles,
        )?,
    })
}

pub fn from_cage(
    id: BodyId,
    placement: RigidPlacement,
    cage: &SubDMesh,
    mode: SubdDisplayModeV2,
) -> R<BrepBodyV2> {
    let topo = topology(cage)?;
    let v_id = |i| VertexId(format!("{}:subd-v{i}", id.0));
    let e_id = |i| EdgeId(format!("{}:subd-e{i}", id.0));
    let c_id = |f, i| CoedgeId(format!("{}:subd-c{f}-{i}", id.0));
    let f_id = |i| FaceId(format!("{}:subd-f{i}", id.0));
    let l_id = |i| LoopId(format!("{}:subd-l{i}", id.0));
    let edge_index: BTreeMap<_, _> = topo
        .edges
        .keys()
        .copied()
        .enumerate()
        .map(|(i, e)| (e, i))
        .collect();
    let vertices = cage
        .vertices
        .iter()
        .enumerate()
        .map(|(i, &position)| Vertex {
            id: v_id(i),
            position,
        })
        .collect();
    let edges = topo
        .edges
        .keys()
        .enumerate()
        .map(|(i, &(a, b))| Edge {
            id: e_id(i),
            start: v_id(a),
            end: v_id(b),
            curve: Curve3D::Line {
                start: cage.vertices[a],
                end: cage.vertices[b],
            },
            domain: UNIT,
        })
        .collect();
    let mut faces = Vec::new();
    let mut loops = Vec::new();
    let mut coedges = Vec::new();
    for (f, q) in cage.faces.iter().enumerate() {
        faces.push(Face {
            id: f_id(f),
            surface: chart(cage, q)?,
            domain: SurfaceDomain { u: UNIT, v: UNIT },
            orientation: Orientation::Forward,
            outer_loop: Some(l_id(f)),
            inner_loops: vec![],
        });
        loops.push(Loop {
            id: l_id(f),
            coedges: (0..4).map(|i| c_id(f, i)).collect(),
        });
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            let key = edge_key(a, b);
            let twin = topo.edges[&key]
                .iter()
                .find(|u| u.0 != f)
                .map(|u| c_id(u.0, u.1));
            coedges.push(Coedge {
                id: c_id(f, i),
                edge: e_id(edge_index[&key]),
                twin,
                orientation: if a < b {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve: PCurve2D::Line {
                    start: UV[i],
                    end: UV[(i + 1) % 4],
                    domain: UNIT,
                },
            });
        }
    }
    let mut creases: Vec<_> = cage
        .creases
        .iter()
        .filter(|(_, s)| **s > 0.)
        .map(|(&(a, b), &sharpness)| SubdCreaseV2 { a, b, sharpness })
        .collect();
    creases.sort_by_key(|c| (c.a, c.b));
    let shells = vec![Shell {
        id: ShellId(format!("{}:subd-shell", id.0)),
        kind: if topo.closed {
            ShellKind::Outer
        } else {
            ShellKind::Open
        },
        faces: faces.iter().map(|f| f.id.clone()).collect(),
    }];
    Ok(BrepBodyV2 {
        schema: BrepSchemaV2::SubD(SubdCageMetaV2 { mode, creases }),
        id,
        placement,
        shells,
        faces,
        loops,
        coedges,
        edges,
        vertices,
    })
}

pub fn to_cage(body: &BrepBodyV2) -> R<SubDMesh> {
    let BrepSchemaV2::SubD(meta) = &body.schema else {
        return Err(invalid("select a native SubD object"));
    };
    let [shell] = body.shells.as_slice() else {
        return Err(invalid("one control shell required"));
    };
    if shell.faces != body.faces.iter().map(|f| f.id.clone()).collect::<Vec<_>>()
        || shell.kind == ShellKind::Void
    {
        return Err(invalid("invalid control shell face order"));
    }
    let vi: BTreeMap<_, _> = body
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (&v.id, i))
        .collect();
    let ei: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let ci: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let li: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    if vi.len() != body.vertices.len()
        || ei.len() != body.edges.len()
        || ci.len() != body.coedges.len()
        || li.len() != body.loops.len()
        || body
            .faces
            .iter()
            .map(|f| &f.id)
            .collect::<BTreeSet<_>>()
            .len()
            != body.faces.len()
    {
        return Err(invalid("duplicate control topology ID"));
    }
    let mut cage = SubDMesh {
        name: "Native SubD".into(),
        vertices: body.vertices.iter().map(|v| v.position).collect(),
        faces: Vec::new(),
        creases: HashMap::new(),
        reflect_plane: None,
    };
    let mut used_loops = BTreeSet::new();
    let mut used_coedges = BTreeSet::new();
    let mut edge_keys = BTreeMap::new();
    let mut edge_uses = BTreeMap::<&EdgeId, Vec<&Coedge>>::new();
    for f in &body.faces {
        if f.orientation != Orientation::Forward
            || f.domain != (SurfaceDomain { u: UNIT, v: UNIT })
            || !f.inner_loops.is_empty()
        {
            return Err(invalid("invalid control face chart"));
        }
        let l = f
            .outer_loop
            .as_ref()
            .and_then(|id| li.get(id).copied())
            .ok_or_else(|| invalid("missing control loop"))?;
        if l.coedges.len() != 4 || !used_loops.insert(&l.id) {
            return Err(invalid("invalid control ring"));
        }
        let mut ring = Vec::new();
        let mut endpoints = Vec::new();
        for (i, id) in l.coedges.iter().enumerate() {
            let c = ci
                .get(id)
                .copied()
                .ok_or_else(|| invalid("missing control coedge"))?;
            if !used_coedges.insert(&c.id)
                || c.pcurve
                    != (PCurve2D::Line {
                        start: UV[i],
                        end: UV[(i + 1) % 4],
                        domain: UNIT,
                    })
            {
                return Err(invalid("invalid control trim"));
            }
            let e = ei
                .get(&c.edge)
                .copied()
                .ok_or_else(|| invalid("missing control edge"))?;
            let a = *vi
                .get(&e.start)
                .ok_or_else(|| invalid("missing control vertex"))?;
            let b = *vi
                .get(&e.end)
                .ok_or_else(|| invalid("missing control vertex"))?;
            if a >= b
                || e.domain != UNIT
                || e.curve
                    != (Curve3D::Line {
                        start: cage.vertices[a],
                        end: cage.vertices[b],
                    })
            {
                return Err(invalid("control edge is not canonical native segment"));
            }
            if edge_keys
                .insert((a, b), &e.id)
                .is_some_and(|id| id != &e.id)
            {
                return Err(invalid("repeated control edge master"));
            }
            edge_uses.entry(&e.id).or_default().push(c);
            let (start, end) = if c.orientation == Orientation::Forward {
                (a, b)
            } else {
                (b, a)
            };
            ring.push(start);
            endpoints.push(end);
        }
        if (0..4).any(|i| endpoints[i] != ring[(i + 1) % 4]) || chart(&cage, &ring)? != f.surface {
            return Err(invalid("control chart differs from its cage ring"));
        }
        cage.faces.push(ring);
    }
    if used_loops.len() != body.loops.len()
        || used_coedges.len() != body.coedges.len()
        || edge_keys.len() != body.edges.len()
    {
        return Err(invalid("orphan control topology"));
    }
    for uses in edge_uses.values() {
        match uses.as_slice() {
            [a] if a.twin.is_none() => {}
            [a, b]
                if a.twin.as_ref() == Some(&b.id)
                    && b.twin.as_ref() == Some(&a.id)
                    && a.orientation != b.orientation => {}
            _ => return Err(invalid("invalid control edge twins")),
        }
    }
    let mut prior = None;
    for c in &meta.creases {
        let key = (c.a, c.b);
        if prior.is_some_and(|p| p >= key) || c.sharpness <= 0. {
            return Err(invalid(
                "creases must be sorted unique nonzero edge records",
            ));
        }
        cage.creases.insert(key, c.sharpness);
        prior = Some(key);
    }
    let topo = topology(&cage)?;
    if topo.closed != (shell.kind == ShellKind::Outer) {
        return Err(invalid("cage boundary does not match shell kind"));
    }
    Ok(cage)
}

/// Duplicate one authored quad as an independent editable SubD cage. New
/// naked boundaries use the ordinary SubD limit rule; this is not a NURBS
/// approximation of the parent limit surface (see explicit ExtractSrf).
pub(super) fn extract_cage_face(body: &BrepBodyV2, face: &FaceId, id: BodyId,
    placement: RigidPlacement) -> R<BrepBodyV2> {
    let source = to_cage(body)?;
    let index = body.faces.iter().position(|f| &f.id == face)
        .ok_or_else(|| invalid("Select a current native SubD face."))?;
    let ring = &source.faces[index];
    let mut creases = HashMap::new();
    for i in 0..4 {
        let j = (i + 1) % 4;
        if let Some(&weight) = source.creases.get(&edge_key(ring[i], ring[j])) {
            creases.insert(edge_key(i, j), weight);
        }
    }
    let cage = SubDMesh {
        name: source.name,
        vertices: ring.iter().map(|&v| source.vertices[v]).collect(),
        faces: vec![vec![0, 1, 2, 3]],
        creases,
        reflect_plane: None,
    };
    from_cage(id, placement, &cage, mode(body))
}

pub fn validate_cage(body: &BrepBodyV2) -> R<()> {
    to_cage(body).map(|_| ())
}

/// Change only the native crease records addressed by body-local edge IDs.
pub(super) fn set_control_edge_creases(
    mut body: BrepBodyV2,
    targets: &[&EdgeId],
    hard: bool,
) -> R<BrepBodyV2> {
    let mut cage = to_cage(&body)?;
    let vertices: BTreeMap<_, _> = body.vertices.iter().enumerate()
        .map(|(index, vertex)| (&vertex.id, index)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|edge| (&edge.id, edge)).collect();
    for &id in targets {
        let edge = edges.get(id).ok_or_else(|| invalid("Select an existing native SubD edge."))?;
        let (&a, &b) = vertices.get(&edge.start).zip(vertices.get(&edge.end))
            .ok_or_else(|| invalid("Missing native SubD control edge endpoint."))?;
        cage.try_set_crease(a, b, if hard { 1. } else { 0. })
            .map_err(|e| invalid(e.to_string()))?;
    }
    let BrepSchemaV2::SubD(meta) = &mut body.schema else {
        return Err(invalid("Select a native SubD object."));
    };
    meta.creases = cage.creases_list().into_iter()
        .map(|item| SubdCreaseV2 { a: item.a, b: item.b, sharpness: item.sharpness })
        .collect();
    Ok(body)
}

/// Rebuild geometry for an unchanged native topology, including already
/// copied/re-IDed bodies. Existing topology handles are never re-minted.
pub fn rebuild_same_topology(
    body: &BrepBodyV2,
    cage: &SubDMesh,
    mode: SubdDisplayModeV2,
) -> R<BrepBodyV2> {
    let old = to_cage(body)?;
    if old.faces != cage.faces || old.vertices.len() != cage.vertices.len() {
        return Err(invalid("control topology changed"));
    }
    topology(cage)?;
    let mut out = body.clone();
    write_cage_geometry(&mut out, cage)?;
    let mut creases: Vec<_> = cage
        .creases
        .iter()
        .filter(|(_, s)| **s > 0.)
        .map(|(&(a, b), &sharpness)| SubdCreaseV2 { a, b, sharpness })
        .collect();
    creases.sort_by_key(|c| (c.a, c.b));
    out.schema = BrepSchemaV2::SubD(SubdCageMetaV2 { mode, creases });
    validate_cage(&out)?;
    Ok(out)
}

// Rewrite geometric carriers only. ID and winding ownership remain with
// the caller; cage rings supply the exact local bilinear face charts.
fn write_cage_geometry(out: &mut BrepBodyV2, cage: &SubDMesh) -> R<()> {
    for (v, &p) in out.vertices.iter_mut().zip(&cage.vertices) {
        v.position = p;
    }
    let vertices: BTreeMap<_, _> = out.vertices.iter().map(|v| (&v.id, v.position)).collect();
    for e in &mut out.edges {
        e.curve = Curve3D::Line {
            start: vertices[&e.start],
            end: vertices[&e.end],
        };
    }
    for (f, q) in out.faces.iter_mut().zip(&cage.faces) {
        f.surface = chart(cage, q)?;
    }
    Ok(())
}

/// Reflect the authoritative cage, reversing winding without recreating
/// topology. Source parity changes once in local coordinates; the world
/// Mirror path installs a separate, proper (right-handed) placement.
pub(super) fn mirror_cage(body: &BrepBodyV2, point: impl Fn(Vec3) -> R<Vec3>) -> R<BrepBodyV2> {
    let mut cage = to_cage(body)?;
    for p in &mut cage.vertices {
        *p = point(*p)?;
    }
    for q in &mut cage.faces {
        q[1..].reverse(); // [a,b,c,d] -> [a,d,c,b]
    }
    let mut out = body.clone();
    let mut slots = BTreeMap::new();
    for ring in &mut out.loops {
        ring.coedges.reverse();
        slots.extend(ring.coedges.iter().enumerate().map(|(i, id)| (id, i)));
    }
    for use_ in &mut out.coedges {
        let i = *slots.get(&use_.id).ok_or_else(|| invalid("missing control coedge slot"))?;
        use_.orientation = match use_.orientation {
            Orientation::Forward => Orientation::Reversed,
            Orientation::Reversed => Orientation::Forward,
        };
        use_.pcurve = PCurve2D::Line {
            start: UV[i],
            end: UV[(i + 1) % 4],
            domain: UNIT,
        };
    }
    write_cage_geometry(&mut out, &cage)?;
    validate_cage(&out)?;
    Ok(out)
}

struct LimitSample {
    positions: Vec<Vec3>,
    faces: Vec<Vec<usize>>,
    source_faces: Vec<usize>,
    wires: Vec<Vec<usize>>,
    crease_vertices: BTreeSet<usize>,
}
/// A Catmull-Clark limit vertex mask on the refined quad cage; not the
/// refined control polygon. Finite semisharp blending is already consumed
/// in refinement; remaining sharpness 1 denotes permanent crease/boundary.
fn limit_vertices(c: &SubDMesh) -> R<Vec<Vec3>> {
    let topo = topology(c)?;
    let mut neighbors = vec![vec![]; c.vertices.len()];
    let mut sharp = vec![vec![]; c.vertices.len()];
    for (&(a, b), uses) in &topo.edges {
        neighbors[a].push(b);
        neighbors[b].push(a);
        if uses.len() == 1 || c.creases.get(&(a, b)).is_some_and(|s| *s >= 1. - 1e-12) {
            sharp[a].push(b);
            sharp[b].push(a);
        }
    }
    Ok(c.vertices
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let s = &sharp[i];
            if s.len() >= 3 {
                return p;
            }
            if s.len() == 2 {
                return (p * 4. + c.vertices[s[0]] + c.vertices[s[1]]) * (1. / 6.);
            }
            let n = neighbors[i].len() as f64;
            let edges = neighbors[i]
                .iter()
                .fold(Vec3::zero(), |a, &j| a + c.vertices[j]);
            let diag = topo.stars[i]
                .iter()
                .fold(Vec3::zero(), |a, &(_, _, j)| a + c.vertices[j]);
            (p * (n * n) + edges * 4. + diag) * (1. / (n * (n + 5.)))
        })
        .collect())
}

fn sample(
    cage: &SubDMesh,
    mut wires: Vec<Vec<usize>>,
    level: usize,
    smooth: bool,
) -> R<LimitSample> {
    let mut refined = cage.clone();
    let mut owners: Vec<_> = (0..cage.faces.len()).collect();
    for _ in 0..level {
        // Edge midpoint indices are the sorted canonical old edge keys,
        // exactly matching tomo_subd::subdivide_once.
        let edge_index: BTreeMap<_, _> = refined
            .edges()
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, refined.vertices.len() + i))
            .collect();
        for path in &mut wires {
            let mut next = Vec::with_capacity(path.len() * 2 - 1);
            for ab in path.windows(2) {
                next.push(ab[0]);
                next.push(edge_index[&edge_key(ab[0], ab[1])]);
            }
            next.push(*path.last().unwrap());
            *path = next;
        }
        owners = owners.into_iter().flat_map(|i| [i; 4]).collect();
        refined = tomo_subd::subdivide_once(&refined);
    }
    let crease_vertices = refined
        .creases
        .iter()
        .filter(|(_, s)| **s >= 1. - 1e-12)
        .flat_map(|(&(a, b), _)| [a, b])
        .collect();
    let positions = if smooth {
        limit_vertices(&refined)?
    } else {
        refined.vertices
    };
    Ok(LimitSample {
        positions,
        faces: refined.faces,
        source_faces: owners,
        wires,
        crease_vertices,
    })
}

fn edge_wires(body: &BrepBodyV2) -> Vec<Vec<usize>> {
    let vi: BTreeMap<_, _> = body
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (&v.id, i))
        .collect();
    body.edges
        .iter()
        .map(|e| vec![vi[&e.start], vi[&e.end]])
        .collect()
}
fn level(cage: &SubDMesh, max: usize, budget: usize) -> usize {
    let mut count = cage.faces.len();
    let mut level = 0;
    while level < max && count <= budget / 4 {
        level += 1;
        count *= 4;
    }
    level
}
fn mode(body: &BrepBodyV2) -> SubdDisplayModeV2 {
    let BrepSchemaV2::SubD(meta) = &body.schema else {
        unreachable!()
    };
    meta.mode
}
pub fn display(body: &BrepBodyV2, tol: f64) -> R<BodyDisplay> {
    let cage = to_cage(body)?;
    let smooth = mode(body) == SubdDisplayModeV2::Smooth;
    let span = cage
        .vertices
        .iter()
        .fold(BoundingBox::empty(), |mut b, &p| {
            b.expand(p);
            b
        });
    let diagonal = (span.max - span.min).length();
    let desired = ((diagonal / tol).max(1.).log2() * 0.5).ceil().clamp(2., 5.) as usize;
    let steps = if smooth {
        level(&cage, desired, 65_536)
    } else {
        0
    };
    let sample = sample(&cage, edge_wires(body), steps, smooth)?;
    let mut mesh = super::tessellate::display_mesh(&body.id);
    let mut triangle_face_ids = Vec::with_capacity(sample.faces.len() * 2);
    let mut normals = vec![Vec3::zero(); sample.positions.len()];
    for q in &sample.faces {
        let [a, b, c, d] = [q[0], q[1], q[2], q[3]];
        let n = (sample.positions[b] - sample.positions[a])
            .cross(sample.positions[c] - sample.positions[a])
            + (sample.positions[c] - sample.positions[a])
                .cross(sample.positions[d] - sample.positions[a]);
        for &i in q {
            normals[i] = normals[i] + n;
        }
    }
    for (&p, n) in sample.positions.iter().zip(normals) {
        mesh.positions.push(super::tessellate::packed(p, tol)?);
        mesh.normals.push(n.normalize().to_f32());
    }
    if smooth {
        for (q, &source) in sample.faces.iter().zip(&sample.source_faces) {
            // Share smooth vertices, but duplicate permanent crease corners
            // so a real sharp fold is never blurred by averaged normals.
            let a = sample.positions[q[0]];
            let b = sample.positions[q[1]];
            let c = sample.positions[q[2]];
            let d = sample.positions[q[3]];
            let normal = ((b - a).cross(c - a) + (c - a).cross(d - a))
                .normalize()
                .to_f32();
            let mut corner = [0u32; 4];
            for (k, &i) in q.iter().enumerate() {
                if sample.crease_vertices.contains(&i) {
                    corner[k] = mesh.positions.len() as u32;
                    mesh.positions
                        .push(super::tessellate::packed(sample.positions[i], tol)?);
                    mesh.normals.push(normal);
                } else {
                    corner[k] = i as u32;
                }
            }
            mesh.indices.extend([
                corner[0], corner[1], corner[2], corner[0], corner[2], corner[3],
            ]);
            triangle_face_ids
                .extend([body.faces[source].id.clone(), body.faces[source].id.clone()]);
        }
    } else {
        // Flat cage shading must be face-varying, not averaged normals.
        mesh.positions.clear();
        mesh.normals.clear();
        for (q, &source) in sample.faces.iter().zip(&sample.source_faces) {
            let [a, b, c, d] = [q[0], q[1], q[2], q[3]];
            let n = ((sample.positions[b] - sample.positions[a])
                .cross(sample.positions[c] - sample.positions[a])
                + (sample.positions[c] - sample.positions[a])
                    .cross(sample.positions[d] - sample.positions[a]))
            .normalize();
            let offset = mesh.positions.len() as u32;
            for &i in q {
                mesh.positions
                    .push(super::tessellate::packed(sample.positions[i], tol)?);
                mesh.normals.push(n.to_f32());
            }
            mesh.indices.extend([
                offset,
                offset + 1,
                offset + 2,
                offset,
                offset + 2,
                offset + 3,
            ]);
            triangle_face_ids
                .extend([body.faces[source].id.clone(), body.faces[source].id.clone()]);
        }
    }
    let mut edge_segment_ids = Vec::new();
    for (path, e) in sample.wires.iter().zip(&body.edges) {
        for ab in path.windows(2) {
            mesh.edges
                .push(super::tessellate::packed(sample.positions[ab[0]], tol)?);
            mesh.edges
                .push(super::tessellate::packed(sample.positions[ab[1]], tol)?);
            edge_segment_ids.push(e.id.clone());
        }
    }
    Ok(BodyDisplay {
        placement: body.placement,
        mesh,
        triangle_face_ids,
        edge_segment_ids,
    })
}

/// Native numerical quadrature of the limit, independently of render
/// buffers. Refine true cage topology, evaluate limit vertices, integrate
/// bilinear limit sampling cells by Gauss nodes; no control-polyhedron mass.
pub struct LimitQuantities {
    pub mass: MassProperties,
    pub face_areas: Vec<f64>,
    pub edge_lengths: Vec<f64>,
}
pub fn limit_quantities(body: &BrepBodyV2, map: impl Fn(Vec3) -> Vec3) -> R<LimitQuantities> {
    let cage = to_cage(body)?;
    let closed = cage.is_closed();
    // Final integration is independent of the selected display mode.
    let steps = level(&cage, 6, 98_304);
    let s = sample(&cage, edge_wires(body), steps, true)?;
    let anchor = map(s.positions[0]);
    let positions: Vec<_> = s.positions.into_iter().map(|p| map(p) - anchor).collect();
    if !finite(anchor) || positions.iter().any(|p| !finite(*p)) {
        return Err(invalid("nonfinite SubD measure placement"));
    }
    let mut bounds = BoundingBox::empty();
    for &p in &positions {
        bounds.expand(p + anchor);
    }
    let mut area = 0.;
    let mut volume = 0.;
    let mut am = Vec3::zero();
    let mut vm = Vec3::zero();
    let mut face_areas = vec![0.; body.faces.len()];
    const X: [f64; 3] = [0.1127016653792583, 0.5, 0.8872983346207417];
    const W: [f64; 3] = [5. / 18., 4. / 9., 5. / 18.];
    for (q, &source) in s.faces.iter().zip(&s.source_faces) {
        let (a, b, c, d) = (
            positions[q[0]],
            positions[q[1]],
            positions[q[2]],
            positions[q[3]],
        );
        for (i, &u) in X.iter().enumerate() {
            for (j, &v) in X.iter().enumerate() {
                let p = a * (1. - u) * (1. - v) + b * u * (1. - v) + c * u * v + d * (1. - u) * v;
                let du = (b - a) * (1. - v) + (c - d) * v;
                let dv = (d - a) * (1. - u) + (c - b) * u;
                let n = du.cross(dv) * W[i] * W[j];
                let da = n.length();
                let flux = p.dot(n);
                area += da;
                face_areas[source] += da;
                am = am + p * da;
                if closed {
                    volume += flux / 3.;
                    vm = vm + p * (flux / 4.);
                }
            }
        }
    }
    if area <= 0. || !area.is_finite() || closed && (volume == 0. || !volume.is_finite()) {
        return Err(invalid("degenerate SubD limit measure"));
    }
    let centroid = if closed {
        vm * (1. / volume)
    } else {
        am * (1. / area)
    } + anchor;
    let edge_lengths = s
        .wires
        .iter()
        .map(|w| {
            w.windows(2)
                .map(|p| positions[p[0]].distance(positions[p[1]]))
                .sum()
        })
        .collect();
    Ok(LimitQuantities {
        mass: MassProperties {
            area,
            volume: volume.abs(),
            centroid,
            bounds,
        },
        face_areas,
        edge_lengths,
    })
}
pub fn measure(body: &BrepBodyV2) -> R<MassProperties> {
    Ok(limit_quantities(body, |p| {
        let f = body.placement.frame();
        f.origin + f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z
    })?
    .mass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    fn pose() -> RigidPlacement {
        RigidPlacement::try_from(Plane::xy()).unwrap()
    }
    #[test]
    fn native_subd_cube_limit_is_not_cage_geometry() {
        let mut cage = SubDMesh::subd_box(Vec3::zero(), 2., 2., 2., 1, 1, 1);
        cage.creases.clear();
        let smooth = from_cage(
            BodyId("cube".into()),
            pose(),
            &cage,
            SubdDisplayModeV2::Smooth,
        )
        .unwrap();
        assert_eq!(
            (
                smooth.vertices.len(),
                smooth.edges.len(),
                smooth.faces.len()
            ),
            (8, 12, 6)
        );
        assert_eq!(to_cage(&smooth).unwrap().faces, cage.faces);
        let d = display(&smooth, 0.01).unwrap();
        assert!(d.mesh.indices.len() > 36);
        assert_eq!(d.triangle_face_ids.len() * 3, d.mesh.indices.len());
        assert_eq!(d.edge_segment_ids.len() * 2, d.mesh.edges.len());
        for f in &smooth.faces {
            assert!(d.triangle_face_ids.contains(&f.id));
        }
        for e in &smooth.edges {
            assert!(d.edge_segment_ids.contains(&e.id));
        }
        let a = measure(&smooth).unwrap();
        assert!(a.volume > 2. && a.volume < 8., "{a:?}");
        assert!(a.area > 3. && a.area < 24.);
        assert!(a.centroid.length() < 1e-9);
        let flat = rebuild_same_topology(&smooth, &cage, SubdDisplayModeV2::Flat).unwrap();
        assert_eq!(display(&flat, 0.01).unwrap().mesh.indices.len(), 36);
        assert_eq!(measure(&flat).unwrap(), a);
        let archived = serde_json::to_string(&smooth).unwrap();
        assert_eq!(
            super::super::migrate::decode_v2_json(&archived).unwrap(),
            smooth
        );
    }

    #[test]
    fn fully_creased_cube_limit_preserves_exact_planar_panels() {
        let mut cage = SubDMesh::subd_box(Vec3::zero(), 2., 2., 2., 1, 1, 1);
        for (a, b) in cage.edges() {
            cage.creases.insert((a, b), 1.);
        }
        let b = from_cage(
            BodyId("sharp".into()),
            pose(),
            &cage,
            SubdDisplayModeV2::Smooth,
        )
        .unwrap();
        let q = measure(&b).unwrap();
        assert!((q.volume - 8.).abs() < 1e-9, "{q:?}");
        assert!((q.area - 24.).abs() < 1e-9);
        assert_eq!(to_cage(&b).unwrap().creases, cage.creases);
        let copy =
            super::super::transform::copy_body(&b, BodyId("sharp-copy".into()), 1e-9).unwrap();
        assert_eq!(to_cage(&copy.body).unwrap().creases, cage.creases);
        assert_ne!(copy.body.vertices[0].id, b.vertices[0].id);
    }

    #[test]
    fn native_open_plane_and_extraordinary_sphere_are_real_manifold_cages() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 4., 3., 2, 3);
        let sheet = from_cage(
            BodyId("open".into()),
            pose(),
            &plane,
            SubdDisplayModeV2::Smooth,
        )
        .unwrap();
        assert_eq!(sheet.shells[0].kind, ShellKind::Open);
        assert_eq!(measure(&sheet).unwrap().volume, 0.);
        assert!(measure(&sheet).unwrap().area > 8.);
        let sphere = SubDMesh::subd_sphere(Vec3::zero(), 1.);
        let body = from_cage(
            BodyId("sphere".into()),
            pose(),
            &sphere,
            SubdDisplayModeV2::Smooth,
        )
        .unwrap();
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert!(display(&body, 0.01).unwrap().triangle_face_ids.len() > sphere.faces.len() * 2);
        let m = measure(&body).unwrap();
        assert!(m.volume > 1. && m.volume < 5., "{m:?}");
    }
}
