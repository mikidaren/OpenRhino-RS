//! Native straight-edged planar workbench exchange. Unlike the historical
//! exact lattice proof, this path keeps authored binary64 metre positions and
//! asks the kernel's full SI topology/planar trim validator to certify them.
use crate::{SkpError, SkpExactDefinition, METRES_PER_INCH};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    measure::measure,
    validate::validate,
    BodyId, BrepBodyV2, BrepSchemaV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop,
    LoopId, Orientation, PCurve2D, ParameterRange, RigidPlacement, Shell, ShellId, ShellKind,
    Surface3D, SurfaceDomain, Vertex, VertexId,
};

pub(super) const TOL: f64 = 1e-9;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
pub(super) fn err(e: impl std::fmt::Display) -> SkpError {
    SkpError::InvalidSkp(e.to_string())
}
pub(super) fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
pub(super) fn vec(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
pub(super) fn inch(p: Vec3) -> [f64; 3] {
    xyz(p).map(|v| v / METRES_PER_INCH)
}

pub(super) type Rings = Vec<(String, Vec<Vec<[f64; 3]>>)>;
pub(super) fn body_rings(body: &BrepBodyV2) -> Result<Rings, SkpError> {
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || body.coedges.iter().any(|c| c.twin.is_none())
    {
        return Err(err("SKP requires one closed planar outer shell"));
    }
    if body
        .faces
        .iter()
        .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || body
            .edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(err(
            "SKP cannot preserve analytic curved surfaces or NURBS without tessellation",
        ));
    }
    validate(body, TOL).map_err(err)?;
    let verts: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    body.faces
        .iter()
        .map(|f| {
            let outer = f
                .outer_loop
                .as_ref()
                .ok_or_else(|| err("SKP face has no outer boundary"))?;
            let rs = std::iter::once(outer)
                .chain(&f.inner_loops)
                .map(|id| {
                    loops[id]
                        .coedges
                        .iter()
                        .map(|id| {
                            let c = coedges[id];
                            let e = edges[&c.edge];
                            let v = if c.orientation == Orientation::Forward {
                                &e.start
                            } else {
                                &e.end
                            };
                            inch(verts[v])
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            Ok((f.id.0.clone(), rs))
        })
        .collect()
}

/// Promote actual SKP face incidence and vertices. No coordinates are snapped
/// to an inch lattice or triangles; a genuine native shell validation is the
/// certificate for decimal and oblique faces.
pub(super) fn body_from_definition(
    def: &SkpExactDefinition,
    id: &str,
) -> Result<BrepBodyV2, SkpError> {
    if !def.complete_source_geometry || def.faces.is_empty() {
        return Err(err("incomplete planar source"));
    }
    let vertices: BTreeMap<_, _> = def
        .vertices_m
        .iter()
        .map(|(&i, &p)| (i, (VertexId(format!("skp-v{i}")), vec(p))))
        .collect();
    let edge_ids: BTreeMap<_, _> = def
        .edges
        .keys()
        .map(|&i| (i, EdgeId(format!("skp-e{i}"))))
        .collect();
    let mut edge_records = Vec::new();
    let mut edge_keys = BTreeSet::new();
    for (&i, e) in &def.edges {
        let [a, b] = e.vertices;
        let (v, w) = (
            vertices.get(&a).ok_or_else(|| err("missing edge vertex"))?,
            vertices.get(&b).ok_or_else(|| err("missing edge vertex"))?,
        );
        if e.curve_id.is_some() || a == b || !edge_keys.insert((a.min(b), a.max(b))) {
            return Err(err("curved or repeated source edge"));
        }
        edge_records.push(Edge {
            id: edge_ids[&i].clone(),
            start: v.0.clone(),
            end: w.0.clone(),
            curve: Curve3D::Line {
                start: v.1,
                end: w.1,
            },
            domain: UNIT,
        });
    }
    let mut faces = Vec::new();
    let mut loops = Vec::new();
    let mut coedges = Vec::new();
    let mut incidence: BTreeMap<_, Vec<(usize, bool)>> = BTreeMap::new();
    for (&i, f) in &def.faces {
        let mut rings = Vec::new();
        for r in &f.loops {
            if r.len() < 3 {
                return Err(err("degenerate source face ring"));
            }
            let mut p = Vec::new();
            let mut next = None;
            let mut first = None;
            for c in r {
                let e = def
                    .edges
                    .get(&c.edge)
                    .ok_or_else(|| err("missing face edge"))?;
                let [a, b] = if c.forward {
                    e.vertices
                } else {
                    [e.vertices[1], e.vertices[0]]
                };
                if next.is_some_and(|old| old != a) {
                    return Err(err("disconnected authored ring"));
                }
                first.get_or_insert(a);
                next = Some(b);
                p.push(vertices[&a].1);
            }
            if next != first {
                return Err(err("open authored ring"));
            }
            rings.push(p);
        }
        let outer = rings
            .first()
            .ok_or_else(|| err("missing authored face outer ring"))?;
        let origin = outer[0];
        let axis = outer
            .iter()
            .zip(outer.iter().cycle().skip(1))
            .fold(Vec3::zero(), |n, (a, b)| {
                n + (*a - origin).cross(*b - origin)
            });
        if !axis.length().is_finite() || axis.length() <= TOL * TOL {
            return Err(err("zero-area face"));
        }
        let frame = Plane::from_origin_normal(origin, axis.normalize());
        let mut u = ParameterRange {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        };
        let mut v = u;
        let mut ids = Vec::new();
        for (j, (r, points)) in f.loops.iter().zip(rings).enumerate() {
            let mut uv = Vec::new();
            for p in points {
                let d = p - origin;
                let (x, y) = (d.dot(frame.x_axis), d.dot(frame.y_axis));
                if frame.point_at(x, y).distance(p) > TOL {
                    return Err(err("source boundary is not planar"));
                }
                u.min = u.min.min(x);
                u.max = u.max.max(x);
                v.min = v.min.min(y);
                v.max = v.max.max(y);
                uv.push([x, y]);
            }
            let lid = LoopId(format!("skp-l{i}:{j}"));
            let mut cids = Vec::new();
            for (k, c) in r.iter().enumerate() {
                let cid = CoedgeId(format!("skp-c{i}:{j}:{k}"));
                cids.push(cid.clone());
                incidence
                    .entry(c.edge)
                    .or_default()
                    .push((coedges.len(), c.forward));
                coedges.push(Coedge {
                    id: cid,
                    edge: edge_ids[&c.edge].clone(),
                    twin: None,
                    orientation: if c.forward {
                        Orientation::Forward
                    } else {
                        Orientation::Reversed
                    },
                    pcurve: PCurve2D::Line {
                        start: uv[k],
                        end: uv[(k + 1) % uv.len()],
                        domain: UNIT,
                    },
                });
            }
            loops.push(Loop {
                id: lid.clone(),
                coedges: cids,
            });
            ids.push(lid);
        }
        faces.push(Face {
            id: FaceId(format!("skp-f{i}")),
            surface: Surface3D::Plane { frame },
            domain: SurfaceDomain { u, v },
            orientation: Orientation::Forward,
            outer_loop: Some(ids.remove(0)),
            inner_loops: ids,
        });
    }
    for i in def.edges.keys() {
        let Some(uses) = incidence.get(i) else {
            return Err(err("loose edge in solid"));
        };
        let &[(a, da), (b, db)] = uses.as_slice() else {
            return Err(err("non-manifold edge"));
        };
        if da == db {
            return Err(err("inconsistent authored edge orientation"));
        }
        coedges[a].twin = Some(coedges[b].id.clone());
        coedges[b].twin = Some(coedges[a].id.clone());
    }
    let b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId(id.into()),
        placement: RigidPlacement::try_from(Plane::xy()).map_err(err)?,
        shells: vec![Shell {
            id: ShellId("skp-shell".into()),
            kind: ShellKind::Outer,
            faces: faces.iter().map(|f| f.id.clone()).collect(),
        }],
        faces,
        loops,
        coedges,
        edges: edge_records,
        vertices: vertices
            .into_values()
            .map(|(id, position)| Vertex { id, position })
            .collect(),
    };
    validate(&b, TOL).map_err(err)?;
    if measure(&b).map_err(err)?.volume <= 0. {
        return Err(err("nonpositive closed solid"));
    }
    Ok(b)
}

pub(super) fn geometry(
    def: &SkpExactDefinition,
    id: &str,
) -> Result<Option<KernelEntityV2>, SkpError> {
    if def.faces.is_empty() && def.edges.is_empty() && def.vertices_m.is_empty() {
        return Ok(None);
    }
    if def.faces.is_empty() && def.edges.len() == 1 && def.vertices_m.len() == 2 {
        let edge = def.edges.values().next().unwrap();
        let [a, b] = edge.vertices;
        let (start, end) = (vec(def.vertices_m[&a]), vec(def.vertices_m[&b]));
        if start.distance(end) <= TOL {
            return Err(err("degenerate straight curve"));
        }
        return Ok(Some(KernelEntityV2::Curve {
            id: EntityIdV2(id.into()),
            curve: Curve3D::Line { start, end },
        }));
    }
    Ok(Some(KernelEntityV2::Body {
        body: body_from_definition(def, id)?,
    }))
}
