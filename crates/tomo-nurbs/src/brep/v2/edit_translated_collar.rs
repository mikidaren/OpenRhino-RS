//! Positive explicit Extrude: add a genuine normal collar to a translated
//! curved cap. The old side carriers and shoulder masters are not moved.
use super::*;

const OP: &str = "push_pull_extrude";

fn checked_shift(p: Vec3, shift: Vec3, t: f64) -> R<Vec3> {
    let q = p + shift;
    if !finite(q) || !close(q - p, shift, t) {
        return Err(unstable(OP, "collar displacement cannot be represented"));
    }
    Ok(q)
}

fn prefix(body: &BrepBodyV2, cap: &FaceId) -> String {
    let ids = body
        .faces
        .iter()
        .map(|f| f.id.0.as_str())
        .chain(body.loops.iter().map(|l| l.id.0.as_str()))
        .chain(body.coedges.iter().map(|c| c.id.0.as_str()))
        .chain(body.edges.iter().map(|e| e.id.0.as_str()))
        .chain(body.vertices.iter().map(|v| v.id.0.as_str()));
    let existing: Vec<_> = ids.collect();
    (0..)
        .map(|i| format!("{}/collar:{i}/", cap.0))
        .find(|p| existing.iter().all(|k| !k.starts_with(p.as_str())))
        .unwrap()
}

fn created(body: &BrepBodyV2, after: &BrepBodyV2, counts: [usize; 5]) -> TopologyEvolution {
    let [v, e, c, l, f] = counts;
    let mut ancestry = same_ids(body);
    ancestry.created.extend(
        after.vertices[v..]
            .iter()
            .map(|k| TopologyId::Vertex(k.id.clone()))
            .chain(
                after.edges[e..]
                    .iter()
                    .map(|k| TopologyId::Edge(k.id.clone())),
            )
            .chain(
                after.coedges[c..]
                    .iter()
                    .map(|k| TopologyId::Coedge(k.id.clone())),
            )
            .chain(
                after.loops[l..]
                    .iter()
                    .map(|k| TopologyId::Loop(k.id.clone())),
            )
            .chain(
                after.faces[f..]
                    .iter()
                    .map(|k| TopologyId::Face(k.id.clone())),
            )
            .map(|entity| TopologyRef {
                body: body.id.clone(),
                entity,
            }),
    );
    ancestry
}

fn face_domain(corners: &[[f64; 2]; 4]) -> SurfaceDomain {
    let (mut lo, mut hi) = (corners[0], corners[0]);
    for p in corners.iter().skip(1) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    SurfaceDomain {
        u: ParameterRange {
            min: lo[0],
            max: hi[0],
        },
        v: ParameterRange {
            min: lo[1],
            max: hi[1],
        },
    }
}

fn side(
    edge: &Edge,
    start: Vec3,
    end: Vec3,
    displacement: Vec3,
    orientation: Orientation,
    t: f64,
) -> R<(Surface3D, [[f64; 2]; 4])> {
    let (surface, mut uv) = match &edge.curve {
        Curve3D::Arc { .. } => {
            let u = edge.domain;
            (
                Surface3D::ExtrudedSurface {
                    profile: edge.curve.clone(),
                    displacement,
                },
                [[u.min, 0.], [u.max, 0.], [u.max, 1.], [u.min, 1.]],
            )
        }
        Curve3D::Line { .. } => {
            let x = (end - start).normalize();
            let n = x.cross(displacement).normalize();
            let frame = Plane {
                origin: start,
                x_axis: x,
                y_axis: n.cross(x),
                normal: n,
            };
            RigidPlacement::try_from(frame)?;
            let uv = [
                projected(frame, start, t, OP)?,
                projected(frame, end, t, OP)?,
                projected(frame, checked_shift(end, displacement, t)?, t, OP)?,
                projected(frame, checked_shift(start, displacement, t)?, t, OP)?,
            ];
            (Surface3D::Plane { frame }, uv)
        }
        _ => {
            return Err(unsupported(
                OP,
                "collar needs native line and arc cap masters",
            ))
        }
    };
    if orientation == Orientation::Reversed {
        uv.swap(0, 1);
        uv.swap(2, 3);
    }
    Ok((surface, uv))
}

pub(in crate::brep::v2) fn try_extrude(
    body: &BrepBodyV2,
    cap: &FaceId,
    distance: f64,
    t: f64,
) -> R<Option<EditedBody>> {
    if distance <= 0. || !translated_cap::is_certified_cap(body, cap, t)? {
        return Ok(None);
    }
    check_distance(distance, t)?;
    let graph = Graph::build(body, t)?;
    let fi = graph.face(cap)?;
    let old = &body.faces[fi];
    if !old.inner_loops.is_empty() {
        return Ok(None);
    }
    let li = graph.loops[old
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported(OP, "missing cap boundary"))?];
    let ports = &body.loops[li].coedges;
    let mut moved = frame(old, OP)?;
    let displacement = normal(old, OP)? * distance;
    moved.origin = checked_shift(moved.origin, displacement, t)?;
    let prefix = prefix(body, cap);
    let mut out = body.clone();
    out.faces[fi].surface = Surface3D::Plane { frame: moved };
    let counts = [
        body.vertices.len(),
        body.edges.len(),
        body.coedges.len(),
        body.loops.len(),
        body.faces.len(),
    ];
    let mut tops = BTreeMap::new();
    let mut rails = BTreeMap::new();
    let mut new_shoulder: BTreeMap<VertexId, usize> = BTreeMap::new();

    for (i, cid) in ports.iter().enumerate() {
        let c = &body.coedges[graph.coedges[cid]];
        let e = &body.edges[graph.edges[&c.edge]];
        let (a, _) = directed_edge(e, c.orientation);
        let old_pos = body.vertices[graph.vertices[a]].position;
        let p = checked_shift(old_pos, displacement, t)?;
        let vid = VertexId(format!("{prefix}v:{i}"));
        let rail = EdgeId(format!("{prefix}g:{i}"));
        if tops.insert(a.clone(), vid.clone()).is_some() {
            return Ok(None); // no single simple ring (e.g. reused endpoint/seam)
        }
        rails.insert(a.clone(), rail.clone());
        out.vertices.push(Vertex {
            id: vid.clone(),
            position: p,
        });
        out.edges.push(Edge {
            id: rail,
            start: a.clone(),
            end: vid,
            curve: Curve3D::Line {
                start: old_pos,
                end: p,
            },
            domain: UNIT,
        });
    }

    for (i, cid) in ports.iter().enumerate() {
        let ci = graph.coedges[cid];
        let c = &body.coedges[ci];
        let e = &body.edges[graph.edges[&c.edge]];
        let (a, z) = directed_edge(e, c.orientation);
        let old_twin_id = c
            .twin
            .as_ref()
            .ok_or_else(|| unsupported(OP, "missing stock shoulder use"))?;
        let old_twin = graph.coedges[old_twin_id];
        let mut top_curve = e.curve.clone();
        match &mut top_curve {
            Curve3D::Line { start, end } => {
                *start = checked_shift(*start, displacement, t)?;
                *end = checked_shift(*end, displacement, t)?;
            }
            Curve3D::Arc { frame, .. } => {
                frame.origin = checked_shift(frame.origin, displacement, t)?
            }
            _ => {
                return Err(unsupported(
                    OP,
                    "collar needs native line and arc cap masters",
                ))
            }
        }
        let top = EdgeId(format!("{prefix}t:{i}"));
        out.edges.push(Edge {
            id: top.clone(),
            start: tops[&e.start].clone(),
            end: tops[&e.end].clone(),
            curve: top_curve,
            domain: e.domain,
        });
        let face = FaceId(format!("{prefix}f:{i}"));
        let ring = LoopId(format!("{prefix}r:{i}"));
        let ids = [0, 1, 2, 3].map(|j| CoedgeId(format!("{prefix}u:{i}:{j}")));
        let (surface, uv) = side(
            e,
            body.vertices[graph.vertices[&e.start]].position,
            body.vertices[graph.vertices[&e.end]].position,
            displacement,
            c.orientation,
            t,
        )?;
        let base = out.coedges.len();
        let old_edge = e.id.clone();
        let uses = [
            (old_edge, c.orientation, Some(old_twin_id.clone())),
            (rails[z].clone(), Orientation::Forward, None),
            (top.clone(), reverse(c.orientation), Some(cid.clone())),
            (rails[a].clone(), Orientation::Reversed, None),
        ];
        for (j, (edge, orientation, twin)) in uses.into_iter().enumerate() {
            out.coedges.push(Coedge {
                id: ids[j].clone(),
                edge,
                twin,
                orientation,
                pcurve: PCurve2D::Line {
                    start: uv[j],
                    end: uv[(j + 1) % 4],
                    domain: UNIT,
                },
            });
        }
        out.coedges[ci].edge = top;
        out.coedges[ci].twin = Some(ids[2].clone());
        out.coedges[old_twin].twin = Some(ids[0].clone());
        for (vid, j) in [(z, 1), (a, 3)] {
            let current = base + j;
            if let Some(other) = new_shoulder.remove(vid) {
                out.coedges[other].twin = Some(ids[j].clone());
                out.coedges[current].twin = Some(out.coedges[other].id.clone());
            } else {
                new_shoulder.insert(vid.clone(), current);
            }
        }
        out.loops.push(Loop {
            id: ring.clone(),
            coedges: ids.into_iter().collect(),
        });
        out.shells[0].faces.push(face.clone());
        out.faces.push(Face {
            id: face,
            surface,
            domain: face_domain(&uv),
            orientation: c.orientation,
            outer_loop: Some(ring),
            inner_loops: vec![],
        });
    }
    if !new_shoulder.is_empty() {
        return Err(unsupported(
            OP,
            "collar rail lacks a reciprocal neighboring owner",
        ));
    }
    crate::brep::v2::validate::validate(&out, t)?;
    let evolution = created(body, &out, counts);
    Ok(Some(EditedBody {
        body: out,
        evolution,
    }))
}
