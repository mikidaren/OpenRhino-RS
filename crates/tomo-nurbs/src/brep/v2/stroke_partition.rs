//! Re-trim affected planar faces in their original surface charts. Adjacent
//! loops take exactly the same edge cuts, including the far side of a solid.
use super::*;
use crate::brep::v2::{
    Coedge, CoedgeId, Edge, EdgeId, FaceId, Loop, LoopId, Orientation, ParameterRange, Vertex,
    VertexId,
};

pub(super) type Rings = Vec<Vec<Vec3>>;
pub(super) type Partition = BTreeMap<usize, Vec<Rings>>;

fn subdivide(ring: &[Vec3], cuts: &[Vec3]) -> Vec<Vec3> {
    let mut result = vec![];
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        result.push(a);
        let delta = b - a;
        let length = delta.length();
        let x = delta * (1. / length);
        let mut inner: Vec<_> = cuts
            .iter()
            .copied()
            .filter(|&p| {
                let u = (p - a).dot(x);
                u > T && u < length - T && (p - a - x * u).length() <= T
            })
            .collect();
        inner.sort_by(|p, q| (*p - a).dot(x).total_cmp(&(*q - a).dot(x)));
        inner.dedup_by(|p, q| (*p - *q).length() <= T);
        result.extend(inner);
    }
    result
}

pub(super) fn partition(
    source: &BrepBodyV2,
    sheets: &[Sheet],
    parts: &Partition,
    stroke: &str,
    cuts: Vec<Vec3>,
) -> Result<BrepBodyV2> {
    partition_with_children(source, sheets, parts, stroke, cuts, |_, _| {})
}

pub(super) fn partition_with_children(
    source: &BrepBodyV2,
    sheets: &[Sheet],
    parts: &Partition,
    stroke: &str,
    mut cuts: Vec<Vec3>,
    mut child: impl FnMut(&FaceId, &FaceId),
) -> Result<BrepBodyV2> {
    let mut out = source.clone();
    out.loops.clear();
    out.coedges.clear();
    out.edges.clear();
    out.faces.clear();
    let mut serial = 0;
    let mut fresh = || {
        serial += 1;
        format!("sl:{stroke}:{serial}")
    };
    let range = ParameterRange { min: 0., max: 1. };
    cuts.extend(
        parts
            .iter()
            .filter(|(i, _)| sheets[**i].id.0 == source.id.0)
            .flat_map(|(_, p)| p.iter().flatten().flatten().copied()),
    );
    let mut twins: BTreeMap<EdgeId, usize> = BTreeMap::new();
    for (i, s) in sheets
        .iter()
        .enumerate()
        .filter(|(_, s)| s.id.0 == source.id.0)
    {
        let original = &source.faces[s.face];
        let Surface3D::Plane { frame } = original.surface else {
            return Err(bad("Missing planar chart."));
        };
        let o = source
            .placement
            .world_point(frame.origin)
            .map_err(BrepV2Error::from)?;
        let x = source
            .placement
            .world_vector(frame.x_axis)
            .map_err(BrepV2Error::from)?;
        let y = source
            .placement
            .world_vector(frame.y_axis)
            .map_err(BrepV2Error::from)?;
        let uv = |p: Vec3| [(p - o).dot(x), (p - o).dot(y)];
        let local = |p: Vec3| {
            let [u, v] = uv(p);
            frame.origin + frame.x_axis * u + frame.y_axis * v
        };
        let winding = |r: &[Vec3]| {
            r.iter()
                .zip(r.iter().cycle().skip(1))
                .map(|(&p, &q)| (p - r[0]).cross(q - r[0]).dot(s.normal))
                .sum::<f64>()
                > 0.
        };
        let forward = winding(&s.rings[0]);
        let regions = parts
            .get(&i)
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&s.rings));
        for (k, rings) in regions.iter().enumerate() {
            let mut face = original.clone();
            if k != 0 {
                face.id = FaceId(fresh());
                child(&original.id, &face.id);
                let shell = out
                    .shells
                    .iter_mut()
                    .find(|sh| sh.faces.contains(&original.id))
                    .ok_or_else(|| bad("Missing face shell."))?;
                shell.faces.push(face.id.clone());
            }
            face.inner_loops.clear();
            for (h, r) in rings.iter().enumerate() {
                let mut ring = subdivide(r, &cuts);
                if winding(&ring) != (forward == (h == 0)) {
                    ring.reverse()
                }
                let mut boundary = Loop {
                    id: LoopId(fresh()),
                    coedges: vec![],
                };
                if h == 0 {
                    face.outer_loop = Some(boundary.id.clone())
                } else {
                    face.inner_loops.push(boundary.id.clone())
                }
                let vertices: Vec<_> = ring
                    .iter()
                    .map(|&p| {
                        let position = local(p);
                        if let Some(old) = out
                            .vertices
                            .iter()
                            .find(|v| (v.position - position).length() <= T)
                        {
                            return old.id.clone();
                        }
                        let id = VertexId(fresh());
                        out.vertices.push(Vertex {
                            id: id.clone(),
                            position,
                        });
                        id
                    })
                    .collect();
                for j in 0..vertices.len() {
                    let m = (j + 1) % ring.len();
                    let (a, b) = (&vertices[j], &vertices[m]);
                    let same = |e: &&Edge| {
                        (&e.start == a && &e.end == b) || (&e.start == b && &e.end == a)
                    };
                    let (edge, orientation) = if let Some(e) = out.edges.iter().find(same) {
                        (
                            e.id.clone(),
                            if &e.start == a {
                                Orientation::Forward
                            } else {
                                Orientation::Reversed
                            },
                        )
                    } else {
                        let e = source
                            .edges
                            .iter()
                            .find(same)
                            .cloned()
                            .unwrap_or_else(|| Edge {
                                id: EdgeId(fresh()),
                                start: a.clone(),
                                end: b.clone(),
                                domain: range,
                                curve: Curve3D::Line {
                                    start: local(ring[j]),
                                    end: local(ring[m]),
                                },
                            });
                        let orientation = if &e.start == a {
                            Orientation::Forward
                        } else {
                            Orientation::Reversed
                        };
                        let key = e.id.clone();
                        out.edges.push(e);
                        (key, orientation)
                    };
                    let id = CoedgeId(fresh());
                    let twin = if let Some(other) = twins.remove(&edge) {
                        out.coedges[other].twin = Some(id.clone());
                        Some(out.coedges[other].id.clone())
                    } else {
                        twins.insert(edge.clone(), out.coedges.len());
                        None
                    };
                    boundary.coedges.push(id.clone());
                    out.coedges.push(Coedge {
                        id,
                        edge,
                        twin,
                        orientation,
                        pcurve: PCurve2D::Line {
                            start: uv(ring[j]),
                            end: uv(ring[m]),
                            domain: range,
                        },
                    });
                }
                out.loops.push(boundary);
            }
            out.faces.push(face);
        }
    }
    validate::validate(&out, T)?;
    Ok(out)
}
