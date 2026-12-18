//! Bounded convex proof over the actual decoded SketchUp coedges. No
//! welding, triangulating, plane fitting, hole filling or inferred faces.
use super::{SkpExactDefinition, SkpSourceId, ordered, pair};
use crate::METRES_PER_INCH;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    BodyId, BrepBodyV2, BrepSchemaV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop,
    LoopId, Orientation, PCurve2D, ParameterRange, RigidPlacement, Shell, ShellId, ShellKind,
    Surface3D, SurfaceDomain, Vertex, VertexId, validate::validate,
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkpConvexPromotionError {
    #[error("source SKP closed convex planar certificate refused: {0}")]
    Unsupported(&'static str),
    #[error("source SKP convex body failed B-Rep v2 validation: {0}")]
    Kernel(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkpPromotedConvexPolyhedron {
    pub body: BrepBodyV2,
    pub vertices: BTreeMap<SkpSourceId, VertexId>,
    pub edges: BTreeMap<SkpSourceId, EdgeId>,
    pub faces: BTreeMap<SkpSourceId, FaceId>,
}

type Lattice = [i128; 3];
type R<T> = Result<T, SkpConvexPromotionError>;
use SkpConvexPromotionError::{Kernel, Unsupported};

// Coordinate magnitude <=2^24 in this fixed dyadic integer lattice,
// differences <=2^25, cross components <=2^51. The largest predicate
// (cross dotted into cross) is bounded by 3*2^102, well inside i128.
const SUBDIVISIONS: f64 = 4096.;
const MAX_LATTICE: f64 = (1 << 24) as f64;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn lattice(p: [f64; 3]) -> R<Lattice> {
    let q = p.map(|x| x * SUBDIVISIONS);
    if q.iter()
        .any(|x| !x.is_finite() || x.abs() > MAX_LATTICE || x.fract() != 0.)
    {
        return Err(Unsupported(
            "source coordinates do not lie on the bounded exact 1/4096-inch lattice",
        ));
    }
    Ok(q.map(|x| x as i128))
}
fn sub(a: Lattice, b: Lattice) -> Lattice {
    std::array::from_fn(|i| a[i] - b[i])
}
fn cross(a: Lattice, b: Lattice) -> Lattice {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: Lattice, b: Lattice) -> i128 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}
fn vec(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

/// Assemble one strictly convex closed, definition-local planar shell from
/// authored source incidence. Each plane is a genuine, unique supporting
/// facet. Flat split faces, concavity, holes, off-lattice coordinates and
/// disconnected/non-manifold source never fall back to a mesh or hull guess.
pub fn promote_skp_exact_convex_planar(
    def: &SkpExactDefinition,
    id: BodyId,
    tolerance: f64,
) -> R<SkpPromotedConvexPolyhedron> {
    if !def.complete_source_geometry || !def.instances.is_empty() {
        return Err(Unsupported("incomplete or nested source definition"));
    }
    if !(4..=128).contains(&def.vertices_in.len())
        || !(6..=378).contains(&def.edges.len())
        || !(4..=252).contains(&def.faces.len())
        || def.vertices_in.len() != def.vertices_m.len()
    {
        return Err(Unsupported(
            "source topology exceeds the bounded convex profile",
        ));
    }
    if !tolerance.is_finite() || tolerance <= 0. || tolerance > 1e-8 {
        return Err(Unsupported(
            "chart validation tolerance must be positive and at most 1e-8 m",
        ));
    }
    let mut source = BTreeMap::new();
    let mut unique = BTreeSet::new();
    let mut metric = BTreeMap::new();
    for (&key, &raw) in &def.vertices_in {
        let p = lattice(raw)?;
        if !unique.insert(p) {
            return Err(Unsupported("duplicate authored vertex position"));
        }
        let m = raw.map(|v| v * METRES_PER_INCH);
        if def.vertices_m.get(&key) != Some(&m) {
            return Err(Unsupported(
                "metric vertex does not match its authored inch coordinate",
            ));
        }
        source.insert(key, p);
        metric.insert(key, vec(m));
    }

    let vertices: BTreeMap<_, _> = source
        .keys()
        .map(|&k| (k, VertexId(format!("skp-v{k}"))))
        .collect();
    let edges: BTreeMap<_, _> = def
        .edges
        .keys()
        .map(|&k| (k, EdgeId(format!("skp-e{k}"))))
        .collect();
    let faces: BTreeMap<_, _> = def
        .faces
        .keys()
        .map(|&k| (k, FaceId(format!("skp-f{k}"))))
        .collect();

    let mut edge_records = Vec::with_capacity(edges.len());
    let mut distinct_edges = BTreeSet::new();
    for (&key, e) in &def.edges {
        let [a, b] = e.vertices;
        if e.curve_id.is_some()
            || a == b
            || !vertices.contains_key(&a)
            || !vertices.contains_key(&b)
            || !distinct_edges.insert(pair(a, b))
        {
            return Err(Unsupported(
                "nonlinear, duplicate, zero-length or unowned source edge",
            ));
        }
        edge_records.push(Edge {
            id: edges[&key].clone(),
            start: vertices[&a].clone(),
            end: vertices[&b].clone(),
            curve: Curve3D::Line {
                start: metric[&a],
                end: metric[&b],
            },
            domain: UNIT,
        });
    }

    let mut records = Vec::with_capacity(faces.len());
    let mut loops = Vec::with_capacity(faces.len());
    let mut coedges = Vec::new();
    let mut incidence = BTreeMap::<SkpSourceId, Vec<(usize, bool)>>::new();
    let mut used = BTreeSet::new();
    for (&key, face) in &def.faces {
        let [row] = face.loops.as_slice() else {
            return Err(Unsupported("holes or missing outer loop"));
        };
        if !(3..=128).contains(&row.len()) {
            return Err(Unsupported("face outside bounded polygon size"));
        }
        let mut corners = Vec::with_capacity(row.len());
        let mut unique_face = BTreeSet::new();
        let (mut previous, mut first) = (None, None);
        for c in row {
            let e = def
                .edges
                .get(&c.edge)
                .ok_or(Unsupported("unowned directed edge"))?;
            let [a, b] = ordered(e, c.forward);
            if previous.is_some_and(|v| v != a) || !unique_face.insert(a) {
                return Err(Unsupported("source face loop is not simple and ordered"));
            }
            first.get_or_insert(a);
            previous = Some(b);
            corners.push(a);
            used.insert(a);
        }
        if first != previous {
            return Err(Unsupported("source face loop is open"));
        }

        let base = source[&corners[0]];
        let n = cross(
            sub(source[&corners[1]], base),
            sub(source[&corners[2]], base),
        );
        if n == [0; 3] {
            return Err(Unsupported("degenerate first source corner turn"));
        }
        // Every vertex not explicitly owned by this face is strictly behind its
        // ordered source plane. No admissible near-plane/tolerance welding.
        for (&k, &p) in &source {
            let side = dot(n, sub(p, base));
            if (unique_face.contains(&k) && side != 0) || (!unique_face.contains(&k) && side >= 0) {
                return Err(Unsupported(
                    "not a unique outward strictly convex source support",
                ));
            }
        }
        // Every non-edge polygon corner is strictly to the interior of every
        // directed boundary edge, stronger than a sequence of same-sign turns.
        for i in 0..corners.len() {
            let next = (i + 1) % corners.len();
            let a = source[&corners[i]];
            let edge = sub(source[&corners[next]], a);
            if corners
                .iter()
                .enumerate()
                .any(|(j, k)| j != i && j != next && dot(n, cross(edge, sub(source[k], a))) <= 0)
            {
                return Err(Unsupported(
                    "non-convex, crossing or collinear source boundary",
                ));
            }
        }

        let origin = metric[&corners[0]];
        let normal = Vec3::new(n[0] as f64, n[1] as f64, n[2] as f64).normalize();
        let frame = Plane::from_origin_normal(origin, normal);
        let mut uv = Vec::with_capacity(corners.len());
        for k in &corners {
            let p = metric[k] - origin;
            let u = p.dot(frame.x_axis);
            let v = p.dot(frame.y_axis);
            if !u.is_finite()
                || !v.is_finite()
                || frame.point_at(u, v).distance(metric[k]) > tolerance / 4.
            {
                return Err(Unsupported(
                    "SI plane trim cannot reproduce an authored vertex",
                ));
            }
            uv.push([u, v]);
        }
        let mut u = ParameterRange {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        };
        let mut v = u;
        for p in &uv {
            u.min = u.min.min(p[0]);
            u.max = u.max.max(p[0]);
            v.min = v.min.min(p[1]);
            v.max = v.max.max(p[1]);
        }
        let lid = LoopId(format!("skp-l{key}"));
        let mut uses = Vec::with_capacity(row.len());
        for (i, c) in row.iter().enumerate() {
            let cid = CoedgeId(format!("skp-c{key}:{i}"));
            incidence
                .entry(c.edge)
                .or_default()
                .push((coedges.len(), c.forward));
            coedges.push(Coedge {
                id: cid.clone(),
                edge: edges[&c.edge].clone(),
                twin: None,
                orientation: if c.forward {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve: PCurve2D::Line {
                    start: uv[i],
                    end: uv[(i + 1) % row.len()],
                    domain: UNIT,
                },
            });
            uses.push(cid);
        }
        loops.push(Loop {
            id: lid.clone(),
            coedges: uses,
        });
        records.push(Face {
            id: faces[&key].clone(),
            surface: Surface3D::Plane { frame },
            domain: SurfaceDomain { u, v },
            orientation: Orientation::Forward,
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
    }
    if used.len() != vertices.len()
        || incidence.len() != edges.len()
        || vertices.len() + faces.len() != edges.len() + 2
    {
        return Err(Unsupported(
            "source closed shell must own every entity and have Euler characteristic two",
        ));
    }
    for uses in incidence.values() {
        let &[(a, dir_a), (b, dir_b)] = uses.as_slice() else {
            return Err(Unsupported(
                "authored edge is not owned by exactly two faces",
            ));
        };
        if dir_a == dir_b {
            return Err(Unsupported("opposite face uses required"));
        }
        coedges[a].twin = Some(coedges[b].id.clone());
        coedges[b].twin = Some(coedges[a].id.clone());
    }

    let placement = RigidPlacement::try_from(Plane::xy()).map_err(|e| Kernel(e.to_string()))?;
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells: vec![Shell {
            id: ShellId("skp-shell".into()),
            kind: ShellKind::Outer,
            faces: records.iter().map(|f| f.id.clone()).collect(),
        }],
        faces: records,
        loops,
        coedges,
        edges: edge_records,
        vertices: vertices
            .iter()
            .map(|(&key, id)| Vertex {
                id: id.clone(),
                position: metric[&key],
            })
            .collect(),
    };
    // v2 additionally checks shell connectivity, vertex links, trim lifts,
    // directed manifold incidence and volumetric closure.
    validate(&body, tolerance).map_err(|e| Kernel(e.to_string()))?;
    Ok(SkpPromotedConvexPolyhedron {
        body,
        vertices,
        edges,
        faces,
    })
}
