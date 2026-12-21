//! Source-level SketchUp import. Display triangulation is never evidence of a solid.
use super::{is_skp_bytes, resolved_version, SkpError, SkpImportOptions, METRES_PER_INCH};
use openskp::model::{Definition, SkpModel};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type SkpSourceId = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkpExactIssue {
    NonFiniteVertex,
    UnitConversionCollision,
    IncompleteClassicRoot,
    MissingEdgeVertex,
    ZeroLengthEdge,
    MissingFaceEdge,
    InvalidFaceLoop,
    HiddenEntity,
    InvalidTransform,
    MissingDefinition,
    InstanceCycle,
    DuplicateDefinitionGuid,
    UnsupportedSourceGeometry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpExactDiagnostic {
    /// None refers to the implicit sketch root.
    pub definition: Option<SkpSourceId>,
    pub entity: Option<SkpSourceId>,
    /// Zero-based placement index, even when older files have no persistent placement ID.
    pub occurrence: Option<usize>,
    pub issue: SkpExactIssue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpExactEdge {
    pub vertices: [SkpSourceId; 2],
    pub curve_id: Option<SkpSourceId>,
    pub persistent_id: u64,
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpDirectedEdge {
    pub edge: SkpSourceId,
    pub forward: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpExactFace {
    pub loops: Vec<Vec<SkpDirectedEdge>>,
    pub persistent_id: u64,
    pub layer: String,
    pub hidden: bool,
}

/// A definition-local transform, not a world-space vertex bake. The matrix
/// keeps the source 3x3 ratios and homogeneous term; only its translation
/// has been converted to metres. None means an authored implicit identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpExactInstance {
    pub source_index: usize,
    pub source_id: Option<SkpSourceId>,
    pub name: String,
    pub definition: SkpSourceId,
    pub matrix_z_up_m: Option<[f64; 13]>,
    /// Original authored ratios and translation in inches, not folded or normalized.
    pub matrix_z_up_in: Option<[f64; 13]>,
    pub layer: String,
    pub hidden: bool,
    pub is_group: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpExactDefinition {
    pub name: String,
    pub guid: String,
    pub is_group: bool,
    /// Original decoded Z-up inch values, retained even when SI rounding aliases them.
    pub vertices_in: BTreeMap<SkpSourceId, [f64; 3]>,
    pub vertices_m: BTreeMap<SkpSourceId, [f64; 3]>,
    pub edges: BTreeMap<SkpSourceId, SkpExactEdge>,
    pub faces: BTreeMap<SkpSourceId, SkpExactFace>,
    pub instances: Vec<SkpExactInstance>,
    /// No skipped/unsupported source geometry may be hidden by promotion.
    pub complete_source_geometry: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpExactImport {
    pub version: String,
    pub root: SkpExactDefinition,
    pub definitions: BTreeMap<SkpSourceId, SkpExactDefinition>,
    pub diagnostics: Vec<SkpExactDiagnostic>,
}

pub fn import_skp_exact_bytes(
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpExactImport, SkpError> {
    if !is_skp_bytes(bytes) {
        return Err(SkpError::InvalidSkp("invalid SketchUp header".into()));
    }
    let mut model = openskp::parse_skp(bytes, &openskp::observability::ParseOptions::default())
        .map_err(|e| SkpError::InvalidSkp(format!("openskp parse failed: {e}")))?;
    model.version = resolved_version(bytes, Some(&model.version));
    import_skp_exact_model(&model, opts)
}

const MAX_GRAPH_ITEMS: usize = 250_000;

#[derive(Default)]
struct Budget {
    vertices: usize,
    faces: usize,
    graph: usize,
}

fn charge(counter: &mut usize, add: usize, limit: usize, what: &str) -> Result<(), SkpError> {
    *counter = counter
        .checked_add(add)
        .filter(|next| *next <= limit)
        .ok_or_else(|| {
            SkpError::BudgetExceeded(format!("exact SKP {what} exceeds limit {limit}"))
        })?;
    Ok(())
}

fn ordered(edge: &SkpExactEdge, forward: bool) -> [SkpSourceId; 2] {
    if forward {
        edge.vertices
    } else {
        [edge.vertices[1], edge.vertices[0]]
    }
}

fn chart(
    loops: &[Vec<openskp::model::CoEdge>],
    edges: &BTreeMap<SkpSourceId, SkpExactEdge>,
) -> Result<Vec<Vec<SkpDirectedEdge>>, SkpExactIssue> {
    if loops.is_empty() {
        return Err(SkpExactIssue::InvalidFaceLoop);
    }
    loops
        .iter()
        .map(|row| {
            if row.len() < 3 {
                return Err(SkpExactIssue::InvalidFaceLoop);
            }
            let mut edges_seen = BTreeSet::new();
            let mut starts = BTreeSet::new();
            let mut out = Vec::with_capacity(row.len());
            let mut previous = None;
            let mut first = None;
            for coedge in row {
                let edge = edges
                    .get(&coedge.edge_id)
                    .ok_or(SkpExactIssue::MissingFaceEdge)?;
                if !matches!(coedge.orientation, -1 | 1) || !edges_seen.insert(coedge.edge_id) {
                    return Err(SkpExactIssue::InvalidFaceLoop);
                }
                let forward = coedge.orientation == 1;
                let [a, b] = ordered(edge, forward);
                if previous.is_some_and(|p| p != a) || !starts.insert(a) {
                    return Err(SkpExactIssue::InvalidFaceLoop);
                }
                first.get_or_insert(a);
                previous = Some(b);
                out.push(SkpDirectedEdge {
                    edge: coedge.edge_id,
                    forward,
                });
            }
            if first != previous {
                return Err(SkpExactIssue::InvalidFaceLoop);
            }
            Ok(out)
        })
        .collect()
}

struct DecodeContext<'a> {
    opts: &'a SkpImportOptions,
    ids: BTreeSet<SkpSourceId>,
    guids: BTreeMap<&'a str, Option<SkpSourceId>>,
    hidden_layers: BTreeSet<&'a str>,
    budget: Budget,
    diagnostics: Vec<SkpExactDiagnostic>,
}

impl DecodeContext<'_> {
    fn diagnostic(
        &mut self,
        definition: Option<SkpSourceId>,
        entity: Option<SkpSourceId>,
        occurrence: Option<usize>,
        issue: SkpExactIssue,
    ) {
        self.diagnostics.push(SkpExactDiagnostic {
            definition,
            entity,
            occurrence,
            issue,
        });
    }

    fn definition(
        &mut self,
        id: Option<SkpSourceId>,
        d: &Definition,
    ) -> Result<SkpExactDefinition, SkpError> {
        charge(&mut self.budget.graph, 1, MAX_GRAPH_ITEMS, "graph size")?;
        for count in [d.edges.len(), d.faces.len(), d.instances.len()] {
            charge(&mut self.budget.graph, count, MAX_GRAPH_ITEMS, "graph size")?;
        }
        charge(
            &mut self.budget.vertices,
            d.vertices.len(),
            self.opts.max_vertices,
            "vertex count",
        )?;
        charge(
            &mut self.budget.faces,
            d.faces.len(),
            self.opts.max_triangles,
            "source face count",
        )?;
        let mut out = SkpExactDefinition {
            name: d.name.clone(),
            guid: d.guid.clone(),
            is_group: d.is_group,
            vertices_in: BTreeMap::new(),
            vertices_m: BTreeMap::new(),
            edges: BTreeMap::new(),
            faces: BTreeMap::new(),
            instances: Vec::new(),
            complete_source_geometry: true,
        };
        if !d.arcs.is_empty()
            || d.is_image
            || !d.section_planes.is_empty()
            || !d.texts.is_empty()
            || !d.dimensions.is_empty()
            || !d.construction_lines.is_empty()
            || !d.construction_points.is_empty()
        {
            out.complete_source_geometry = false;
            self.diagnostic(id, None, None, SkpExactIssue::UnsupportedSourceGeometry);
        }
        let mut metric_keys = BTreeMap::new();
        for (&key, vertex) in &d.vertices {
            let raw = [vertex.x, vertex.y, vertex.z];
            let p = raw.map(|x| x * METRES_PER_INCH);
            if p.iter().any(|x| !x.is_finite()) {
                out.complete_source_geometry = false;
                self.diagnostic(id, Some(key), None, SkpExactIssue::NonFiniteVertex);
            } else {
                let canonical_bits = |q: [f64; 3]| q.map(|v| if v == 0. { 0 } else { v.to_bits() });
                let old = metric_keys
                    .entry(canonical_bits(p))
                    .or_insert(canonical_bits(raw));
                if *old != canonical_bits(raw) {
                    out.complete_source_geometry = false;
                    self.diagnostic(id, Some(key), None, SkpExactIssue::UnitConversionCollision);
                }
                out.vertices_in.insert(key, raw);
                out.vertices_m.insert(key, p);
            }
        }
        for (&key, edge) in &d.edges {
            let (a, b) = (
                out.vertices_m.get(&edge.v1_id),
                out.vertices_m.get(&edge.v2_id),
            );
            let issue = match (a, b) {
                (Some(a), Some(b)) if a != b => None,
                (Some(_), Some(_)) => Some(SkpExactIssue::ZeroLengthEdge),
                _ => Some(SkpExactIssue::MissingEdgeVertex),
            };
            if let Some(issue) = issue {
                out.complete_source_geometry = false;
                self.diagnostic(id, Some(key), None, issue);
            } else {
                // Hide is presentation metadata for a face-bounded edge, not a
                // reason to erase source boundary topology.
                out.edges.insert(
                    key,
                    SkpExactEdge {
                        vertices: [edge.v1_id, edge.v2_id],
                        curve_id: edge.curve_id,
                        persistent_id: edge.persistent_id,
                        hidden: edge.hidden,
                    },
                );
            }
        }
        for (&key, face) in &d.faces {
            for row in &face.loops {
                charge(
                    &mut self.budget.graph,
                    row.len(),
                    MAX_GRAPH_ITEMS,
                    "graph size",
                )?;
            }
            let hidden = face.hidden || self.hidden_layers.contains(face.layer.as_str());
            if !self.opts.include_hidden_layers && hidden {
                out.complete_source_geometry = false;
                self.diagnostic(id, Some(key), None, SkpExactIssue::HiddenEntity);
                continue;
            }
            match chart(&face.loops, &out.edges) {
                Ok(loops) => {
                    out.faces.insert(
                        key,
                        SkpExactFace {
                            loops,
                            persistent_id: face.persistent_id,
                            layer: face.layer.clone(),
                            hidden,
                        },
                    );
                }
                Err(issue) => {
                    out.complete_source_geometry = false;
                    self.diagnostic(id, Some(key), None, issue);
                }
            }
        }
        for (index, item) in d.instances.iter().enumerate() {
            let hidden = item.hidden || self.hidden_layers.contains(item.layer.as_str());
            let resolved = if item.ref_idx.is_some_and(|key| self.ids.contains(&key)) {
                item.ref_idx
            } else {
                self.guids.get(item.guid.as_str()).copied().flatten()
            };
            let matrix = if item.matrix.is_empty() {
                Ok(None)
            } else {
                <[f64; 13]>::try_from(item.matrix.as_slice())
                    .ok()
                    .and_then(|mut m| {
                        for t in &mut m[9..12] {
                            *t *= METRES_PER_INCH;
                        }
                        (m[12] != 0. && m.iter().all(|x| x.is_finite())).then_some(Some(m))
                    })
                    .ok_or(SkpExactIssue::InvalidTransform)
            };
            let issue = if !self.opts.include_hidden_layers && hidden {
                Some(SkpExactIssue::HiddenEntity)
            } else if resolved.is_none() {
                Some(
                    if self
                        .guids
                        .get(item.guid.as_str())
                        .is_some_and(Option::is_none)
                    {
                        SkpExactIssue::DuplicateDefinitionGuid
                    } else {
                        SkpExactIssue::MissingDefinition
                    },
                )
            } else {
                matrix.as_ref().err().copied()
            };
            if let Some(issue) = issue {
                out.complete_source_geometry = false;
                self.diagnostic(id, item.id, Some(index), issue);
                continue;
            }
            if let (Some(definition), Ok(matrix_z_up_m)) = (resolved, matrix) {
                out.instances.push(SkpExactInstance {
                    source_index: index,
                    source_id: item.id,
                    name: item.name.clone(),
                    definition,
                    matrix_z_up_m,
                    matrix_z_up_in: item.matrix.as_slice().try_into().ok(),
                    layer: item.layer.clone(),
                    hidden,
                    is_group: item.is_group,
                });
            }
        }
        Ok(out)
    }
}

/// Additive raw-source entry point for already decoded data. No rendering mesh
/// or guessed topology is accepted by this API.
pub fn import_skp_exact_model(
    model: &SkpModel,
    opts: &SkpImportOptions,
) -> Result<SkpExactImport, SkpError> {
    let mut guids = BTreeMap::new();
    for (&id, d) in &model.definitions {
        if !d.guid.is_empty() {
            guids
                .entry(d.guid.as_str())
                .and_modify(|v| *v = None)
                .or_insert(Some(id));
        }
    }
    let mut cx = DecodeContext {
        opts,
        ids: model.definitions.keys().copied().collect(),
        guids,
        hidden_layers: model
            .layers
            .iter()
            .filter(|l| l.hidden)
            .map(|l| l.name.as_str())
            .collect(),
        budget: Budget::default(),
        diagnostics: Vec::new(),
    };
    let mut root = cx.definition(None, model.root())?;
    if model.unread_root_entities != 0 {
        root.complete_source_geometry = false;
        cx.diagnostic(None, None, None, SkpExactIssue::IncompleteClassicRoot);
    }
    let mut definitions = BTreeMap::new();
    for (&id, d) in &model.definitions {
        definitions.insert(id, cx.definition(Some(id), d)?);
    }
    // Iterative DFS: component instances are shared graph edges, not copied
    // geometry. Remove only deterministic back-edges and name every refusal.
    let mut visited = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut back_edges = Vec::new();
    for seed in definitions.keys().copied() {
        if !visited.insert(seed) {
            continue;
        }
        active.insert(seed);
        let mut stack = vec![(seed, 0)];
        while let Some((key, index)) = stack.last_mut() {
            let Some(item) = definitions[key].instances.get(*index) else {
                active.remove(key);
                stack.pop();
                continue;
            };
            let from = *key;
            *index += 1;
            if active.contains(&item.definition) {
                back_edges.push((from, item.source_index, item.source_id));
            } else if visited.insert(item.definition) {
                active.insert(item.definition);
                stack.push((item.definition, 0));
            }
        }
    }
    let mut blocked: BTreeMap<SkpSourceId, BTreeSet<usize>> = BTreeMap::new();
    for (parent, index, key) in back_edges {
        cx.diagnostic(Some(parent), key, Some(index), SkpExactIssue::InstanceCycle);
        blocked.entry(parent).or_default().insert(index);
    }
    for (parent, indexes) in blocked {
        if let Some(def) = definitions.get_mut(&parent) {
            def.complete_source_geometry = false;
            def.instances
                .retain(|item| !indexes.contains(&item.source_index));
        }
    }
    Ok(SkpExactImport {
        version: model.version.clone(),
        root,
        definitions,
        diagnostics: cx.diagnostics,
    })
}

use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    primitives::create_box, validate::validate, BodyId, BrepBodyV2, EdgeId, FaceId, RigidPlacement,
    VertexId,
};

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum SkpBoxPromotionError {
    #[error("source SKP definition is outside exact cardinal-box coverage: {0}")]
    Unsupported(&'static str),
    #[error("B-Rep kernel declined exact SKP box: {0}")]
    Kernel(String),
}

/// Source entity handles remain definition-local; callers place the one
/// promoted definition under each preserved occurrence independently.
#[derive(Debug, Clone, PartialEq)]
pub struct SkpPromotedBox {
    pub body: BrepBodyV2,
    pub vertices: BTreeMap<SkpSourceId, VertexId>,
    pub edges: BTreeMap<SkpSourceId, EdgeId>,
    pub faces: BTreeMap<SkpSourceId, FaceId>,
}

fn pair<T: Ord>(a: T, b: T) -> (T, T) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Promote one certified, definition-local, native cardinal box. This API
/// accepts no display triangles and never fills in omitted faces or repairs
/// loop directions. It does not bake or interpret instance transforms.
pub fn promote_skp_exact_box(
    def: &SkpExactDefinition,
    id: BodyId,
    geometry_tol: f64,
) -> Result<SkpPromotedBox, SkpBoxPromotionError> {
    use SkpBoxPromotionError::{Kernel, Unsupported};
    if !def.complete_source_geometry || !def.instances.is_empty() {
        return Err(Unsupported(
            "filtered, unsupported, or nested source geometry",
        ));
    }
    if (def.vertices_m.len(), def.edges.len(), def.faces.len()) != (8, 12, 6) {
        return Err(Unsupported(
            "expected 8 corners, 12 authored edges and 6 authored faces",
        ));
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in def.vertices_m.values() {
        for j in 0..3 {
            if !p[j].is_finite() {
                return Err(Unsupported("non-finite source vertex"));
            }
            lo[j] = lo[j].min(p[j]);
            hi[j] = hi[j].max(p[j]);
        }
    }
    let size: [f64; 3] = std::array::from_fn(|j| hi[j] - lo[j]);
    if size.iter().any(|d| !d.is_finite() || *d <= 0.) {
        return Err(Unsupported("unrepresentable positive extent"));
    }
    let mut corners = BTreeMap::new();
    let mut masks = BTreeSet::new();
    for (&key, p) in &def.vertices_m {
        let mut m = 0u8;
        for k in 0..3 {
            if p[k] == hi[k] {
                m |= 1 << k;
            } else if p[k] != lo[k] {
                return Err(Unsupported("non-cardinal source corner"));
            }
        }
        if !masks.insert(m) {
            return Err(Unsupported("duplicate source corner"));
        }
        corners.insert(key, m);
    }
    let mut edges_by_corners = BTreeMap::new();
    for (&key, edge) in &def.edges {
        if edge.curve_id.is_some() {
            return Err(Unsupported(
                "edges must be authored ungrouped straight segments",
            ));
        }
        let [a, b] = edge.vertices.map(|v| corners.get(&v).copied());
        let (Some(a), Some(b)) = (a, b) else {
            return Err(Unsupported("unowned edge endpoint"));
        };
        if (a ^ b).count_ones() != 1 || edges_by_corners.insert(pair(a, b), key).is_some() {
            return Err(Unsupported("invalid or duplicate physical box edge"));
        }
    }
    let mut owners = BTreeMap::<SkpSourceId, [usize; 2]>::new();
    let mut faces_by_bits = BTreeMap::new();
    for (&key, face) in &def.faces {
        let [row] = face.loops.as_slice() else {
            return Err(Unsupported("face has no single outer loop"));
        };
        if row.len() != 4 {
            return Err(Unsupported("face is not one original authored quad"));
        }
        let mut bits = [0u8; 4];
        let mut ends = [0u8; 4];
        for (i, c) in row.iter().enumerate() {
            let e = def
                .edges
                .get(&c.edge)
                .ok_or(Unsupported("unowned face edge"))?;
            let [a, b] = ordered(e, c.forward);
            bits[i] = *corners.get(&a).ok_or(Unsupported("unowned face start"))?;
            ends[i] = *corners.get(&b).ok_or(Unsupported("unowned face end"))?;
            owners.entry(c.edge).or_default()[usize::from(c.forward)] += 1;
        }
        if (0..4).any(|i| ends[i] != bits[(i + 1) % 4])
            || bits.into_iter().collect::<BTreeSet<_>>().len() != 4
        {
            return Err(Unsupported("quad loop is not closed and simple"));
        }
        let axis = (0..3)
            .find(|j| bits.iter().all(|&b| b & (1 << j) == bits[0] & (1 << j)))
            .ok_or(Unsupported("quad does not lie on one cardinal support"))?;
        let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
        let area2: i32 = (0..4)
            .map(|i| {
                let a = bits[i];
                let b = bits[(i + 1) % 4];
                i32::from(((a >> u) & 1) * ((b >> v) & 1))
                    - i32::from(((b >> u) & 1) * ((a >> v) & 1))
            })
            .sum();
        let outward = if bits[0] & (1 << axis) == 0 { -2 } else { 2 };
        if area2 != outward {
            return Err(Unsupported("face directions are not consistently outward"));
        }
        let mut sorted = bits;
        sorted.sort_unstable();
        if faces_by_bits.insert(sorted, key).is_some() {
            return Err(Unsupported("duplicate face support"));
        }
    }
    if owners.len() != 12 || owners.values().any(|p| *p != [1, 1]) {
        return Err(Unsupported(
            "each authored edge must have two opposite owners",
        ));
    }
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(lo[0], lo[1], lo[2]),
        ..Plane::xy()
    })
    .map_err(|e| Kernel(e.to_string()))?;
    let body =
        create_box(id, placement, size[0], size[1], size[2]).map_err(|e| Kernel(e.to_string()))?;
    validate(&body, geometry_tol).map_err(|e| Kernel(e.to_string()))?;
    let mut vertices = BTreeMap::new();
    let mut bits_by_vertex = BTreeMap::new();
    for v in &body.vertices {
        let p = body
            .placement
            .world_point(v.position)
            .map_err(|e| Kernel(e.to_string()))?;
        let source = def
            .vertices_m
            .iter()
            .find(|(_, q)| **q == [p.x, p.y, p.z])
            .map(|(i, _)| *i)
            .ok_or(Unsupported(
                "box placement does not reproduce all source coordinates exactly",
            ))?;
        vertices.insert(source, v.id.clone());
        bits_by_vertex.insert(v.id.clone(), corners[&source]);
    }
    let mut edges = BTreeMap::new();
    let mut end_bits = BTreeMap::new();
    for e in &body.edges {
        let a = *bits_by_vertex
            .get(&e.start)
            .ok_or(Unsupported("unowned kernel vertex"))?;
        let b = *bits_by_vertex
            .get(&e.end)
            .ok_or(Unsupported("unowned kernel vertex"))?;
        let key = *edges_by_corners
            .get(&pair(a, b))
            .ok_or(Unsupported("unowned kernel edge"))?;
        edges.insert(key, e.id.clone());
        end_bits.insert(e.id.clone(), [a, b]);
    }
    let mut faces = BTreeMap::new();
    for f in &body.faces {
        let ring = f
            .outer_loop
            .as_ref()
            .and_then(|id| body.loops.iter().find(|l| &l.id == id))
            .ok_or(Unsupported("unowned kernel face loop"))?;
        let mut bits = BTreeSet::<u8>::new();
        for id in &ring.coedges {
            let coedge = body
                .coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or(Unsupported("unowned kernel coedge"))?;
            bits.extend(
                end_bits
                    .get(&coedge.edge)
                    .ok_or(Unsupported("unowned kernel coedge edge"))?
                    .iter()
                    .copied(),
            );
        }
        let bits: [u8; 4] = bits
            .into_iter()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| Unsupported("kernel face is not a quad"))?;
        let key = *faces_by_bits
            .get(&bits)
            .ok_or(Unsupported("unowned kernel support"))?;
        faces.insert(key, f.id.clone());
    }
    if (vertices.len(), edges.len(), faces.len()) != (8, 12, 6) {
        return Err(Unsupported("non-bijective source to kernel ownership"));
    }
    Ok(SkpPromotedBox {
        body,
        vertices,
        edges,
        faces,
    })
}

#[cfg(test)]
#[path = "exact_import_tests.rs"]
mod tests;

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum SkpOccurrencePromotionError {
    #[error("SKP occurrence is missing its referenced definition")]
    MissingDefinition,
    #[error("SKP occurrence matrix is not finite")]
    InvalidTransform,
    #[error("SKP homogeneous scale is not exactly one; preserved, not baked")]
    HomogeneousScale,
    #[error("SKP linear transform is not an exact signed permutation; preserved, not baked")]
    UnsupportedLinearTransform,
    #[error("SKP occurrence reflects orientation; preserved, not baked")]
    Reflection,
    #[error(
        "SKP occurrence plus body origin cannot be composed without losing a translation residual"
    )]
    TranslationPrecision,
    #[error(transparent)]
    Box(#[from] SkpBoxPromotionError),
}

impl SkpExactInstance {
    /// This bounded downstream gate deliberately admits only exact proper
    /// cardinal rotations, not approximate orthogonality. Unsupported
    /// rotations, reflections and scales remain inspectable in the source graph.
    pub fn proper_cardinal_placement(&self) -> Result<RigidPlacement, SkpOccurrencePromotionError> {
        RigidPlacement::try_from(self.cardinal_frame(false)?)
            .map_err(|_| SkpOccurrencePromotionError::InvalidTransform)
    }
    fn cardinal_frame(&self, allow_reflection: bool) -> Result<Plane, SkpOccurrencePromotionError> {
        use SkpOccurrencePromotionError::*;
        let Some(m) = self.matrix_z_up_m else {
            return Ok(Plane::xy());
        };
        if !m.iter().all(|x| x.is_finite()) {
            return Err(InvalidTransform);
        }
        // OpenSKP's 13-value matrix uses t' = s (A p + t), not A p + t.
        // Admit only s=1 rather than misapplying or silently dropping it.
        if m[12] != 1. {
            return Err(HomogeneousScale);
        }
        let signed_axis = |v: [f64; 3]| {
            v.iter().filter(|x| **x == 0.).count() == 2 && v.iter().any(|x| x.abs() == 1.)
        };
        let rows = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
        let columns = [[m[0], m[3], m[6]], [m[1], m[4], m[7]], [m[2], m[5], m[8]]];
        if !rows.into_iter().all(signed_axis) || !columns.into_iter().all(signed_axis) {
            return Err(UnsupportedLinearTransform);
        }
        let [x_axis, y_axis, normal] = columns.map(|a| Vec3::new(a[0], a[1], a[2]));
        if x_axis.cross(y_axis) != normal && !allow_reflection {
            return Err(Reflection);
        }
        Ok(Plane {
            origin: Vec3::new(m[9], m[10], m[11]),
            x_axis,
            y_axis,
            normal,
        })
    }
}

fn exact_translation_sum(a: f64, b: f64) -> Option<f64> {
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let sum = large + small;
    (sum.is_finite() && small - (sum - large) == 0.).then_some(sum)
}

impl SkpExactImport {
    /// Produce one bounded exact placed box in the occurrence's immediate
    /// parent frame. Callers must retain/validate the full parent chain;
    /// this never flattens multiple nested placements.
    pub fn promote_box_occurrence(
        &self,
        instance: &SkpExactInstance,
        id: BodyId,
        geometry_tol: f64,
    ) -> Result<SkpPromotedBox, SkpOccurrencePromotionError> {
        use SkpOccurrencePromotionError as E;
        let def = self
            .definitions
            .get(&instance.definition)
            .ok_or(E::MissingDefinition)?;
        let placement = instance.proper_cardinal_placement()?;
        let mut solid = promote_skp_exact_box(def, id, geometry_tol)?;
        solid.body.placement = compose_frames(placement, solid.body.placement)?;
        validate(&solid.body, geometry_tol)
            .map_err(|e| SkpBoxPromotionError::Kernel(e.to_string()))?;
        Ok(solid)
    }
}

#[path = "exact_convex_polyhedron.rs"]
mod convex_polyhedron;
pub use convex_polyhedron::*;

use tomo_nurbs::brep::v2::{
    command::KernelReplyV2,
    session::{KernelSessionErrorV2, KernelSessionV2},
};

/// The occurrence address uses an authored ID when available, otherwise its
/// original sibling index. Definition IDs alone cannot distinguish instances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkpBatchOccurrence {
    pub definition: SkpSourceId,
    pub source_id: Option<SkpSourceId>,
    pub source_index: usize,
    pub name: String,
    pub is_group: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkpBatchBodySource {
    pub body: BodyId,
    /// Empty for loose geometry owned by the root, otherwise root to leaf.
    pub path: Vec<SkpBatchOccurrence>,
    pub vertices: BTreeMap<SkpSourceId, VertexId>,
    pub edges: BTreeMap<SkpSourceId, EdgeId>,
    pub faces: BTreeMap<SkpSourceId, FaceId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkpBatchReceipt {
    pub change: KernelReplyV2,
    pub sources: Vec<SkpBatchBodySource>,
}

#[derive(Debug, thiserror::Error)]
pub enum SkpBatchImportError {
    #[error(transparent)]
    Decode(#[from] SkpError),
    #[error("SKP exact batch refused {address}: {reason}")]
    Unsupported { address: String, reason: String },
    #[error(transparent)]
    Session(#[from] KernelSessionErrorV2),
}

fn batch_error(address: &str, reason: impl ToString) -> SkpBatchImportError {
    SkpBatchImportError::Unsupported {
        address: address.to_owned(),
        reason: reason.to_string(),
    }
}

// Each admitted A is an exact signed permutation. Reject loss of the
// translation residual while composing a hierarchy; never flatten into f32.
fn compose_frames(
    parent: RigidPlacement,
    child: RigidPlacement,
) -> Result<RigidPlacement, SkpOccurrencePromotionError> {
    use SkpOccurrencePromotionError::{InvalidTransform, TranslationPrecision};
    let frame = child.frame();
    let direction = |v| parent.world_vector(v).map_err(|_| InvalidTransform);
    let local = direction(frame.origin)?;
    let base = parent.frame().origin;
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(
            exact_translation_sum(base.x, local.x).ok_or(TranslationPrecision)?,
            exact_translation_sum(base.y, local.y).ok_or(TranslationPrecision)?,
            exact_translation_sum(base.z, local.z).ok_or(TranslationPrecision)?,
        ),
        x_axis: direction(frame.x_axis)?,
        y_axis: direction(frame.y_axis)?,
        normal: direction(frame.normal)?,
    })
    .map_err(|_| InvalidTransform)
}

/// Signed-cardinal composition — no rounded basis normalisation. Only
/// certified signed permutations from source admission enter here.
fn compose_cardinal(
    parent: Plane,
    child: Plane,
    allow_reflection: bool,
) -> Result<Plane, SkpOccurrencePromotionError> {
    use SkpOccurrencePromotionError::{InvalidTransform, TranslationPrecision};
    if !allow_reflection {
        return Ok(compose_frames(
            RigidPlacement::try_from(parent).map_err(|_| InvalidTransform)?,
            RigidPlacement::try_from(child).map_err(|_| InvalidTransform)?,
        )?
        .frame());
    }
    let d = |v: Vec3| parent.x_axis * v.x + parent.y_axis * v.y + parent.normal * v.z;
    let local = d(child.origin);
    let base = parent.origin;
    Ok(Plane {
        origin: Vec3::new(
            exact_translation_sum(base.x, local.x).ok_or(TranslationPrecision)?,
            exact_translation_sum(base.y, local.y).ok_or(TranslationPrecision)?,
            exact_translation_sum(base.z, local.z).ok_or(TranslationPrecision)?,
        ),
        x_axis: d(child.x_axis),
        y_axis: d(child.y_axis),
        normal: d(child.normal),
    })
}

#[path = "exact_occurrence.rs"]
mod occurrence;
#[derive(Clone, Copy)]
enum BatchPose {
    Cardinal(Plane),
    Architectural(occurrence::Affine),
}

struct BatchPlan<'a> {
    allow_reflection: bool,
    doc: &'a SkpExactImport,
    opts: &'a SkpImportOptions,
    vertices: usize,
    faces: usize,
    work: usize,
    bodies: Vec<BrepBodyV2>,
    sources: Vec<SkpBatchBodySource>,
}

impl BatchPlan<'_> {
    fn visit(
        &mut self,
        definition: &SkpExactDefinition,
        address: &str,
        pose: BatchPose,
        path: &mut Vec<SkpBatchOccurrence>,
    ) -> Result<(), SkpBatchImportError> {
        if path.len() > 64 {
            return Err(batch_error(address, "instance hierarchy exceeds 64 levels"));
        }
        charge(&mut self.work, 1, MAX_GRAPH_ITEMS, "expanded graph size")?;
        if !definition.complete_source_geometry {
            return Err(batch_error(
                address,
                "source geometry was filtered or incomplete",
            ));
        }
        let has_geometry = !definition.vertices_m.is_empty()
            || !definition.edges.is_empty()
            || !definition.faces.is_empty();
        if has_geometry {
            if self.bodies.len() >= 4096 {
                return Err(batch_error(address, "more than 4096 bodies in one import"));
            }
            charge(
                &mut self.vertices,
                definition.vertices_m.len(),
                self.opts.max_vertices,
                "placed vertices",
            )?;
            charge(
                &mut self.faces,
                definition.faces.len(),
                self.opts.max_triangles,
                "placed faces",
            )?;
            charge(
                &mut self.work,
                definition.edges.len(),
                MAX_GRAPH_ITEMS,
                "placed edges",
            )?;
            for face in definition.faces.values() {
                for row in &face.loops {
                    charge(&mut self.work, row.len(), MAX_GRAPH_ITEMS, "placed coedges")?;
                }
            }
            // Bound cloning by expanded topology budgets. Nested instances
            // are visited separately; no sibling or parent transform is baked.
            let local;
            let solid_def = if definition.instances.is_empty() {
                definition
            } else {
                local = SkpExactDefinition {
                    instances: Vec::new(),
                    name: String::new(),
                    guid: String::new(),
                    is_group: definition.is_group,
                    complete_source_geometry: true,
                    vertices_in: definition.vertices_in.clone(),
                    vertices_m: definition.vertices_m.clone(),
                    edges: definition.edges.clone(),
                    faces: definition.faces.clone(),
                };
                &local
            };
            let id = BodyId(address.to_owned());
            let (mut body, vertices, edges, faces) =
                match promote_skp_exact_convex_planar(solid_def, id.clone(), 1e-9) {
                    Ok(s) => (s.body, s.vertices, s.edges, s.faces),
                    Err(convex) => match promote_skp_exact_box(solid_def, id.clone(), 1e-9) {
                        Ok(s) => (s.body, s.vertices, s.edges, s.faces),
                        Err(b) if matches!(pose, BatchPose::Architectural(_)) => {
                            let s = crate::exact_planar_polyhedron::promote_skp_exact_planar(
                                solid_def,
                                id.clone(),
                                1e-9,
                            )
                            .map_err(|e| batch_error(address, format!("{e}; {convex}; {b}")))?;
                            (s.body, s.vertices, s.edges, s.faces)
                        }
                        Err(e) => return Err(batch_error(address, format!("{convex}; {e}"))),
                    },
                };
            match pose {
                BatchPose::Architectural(affine) => affine
                    .place(&mut body)
                    .and_then(|()| affine.certify_sources(&body, solid_def, &vertices))
                    .map_err(|e| batch_error(address, e))?,
                BatchPose::Cardinal(pose) => {
                    let mut frame =
                        compose_cardinal(pose, body.placement.frame(), self.allow_reflection)
                            .map_err(|e| batch_error(address, e))?;
                    if frame.x_axis.cross(frame.y_axis) != frame.normal {
                        use tomo_nurbs::brep::v2::transform::{TransformAxis, mirror_body};
                        // Factor the reflection as a proper pose times a local X
                        // reflection. Mirror the actual B-Rep topology, never a mesh.
                        // The mirror operation retains all source topology IDs.
                        body = mirror_body(&body, TransformAxis::X, 0., 1e-9)
                            .map_err(|e| batch_error(address, e))?
                            .body;
                        frame.x_axis = -frame.x_axis;
                    }
                    body.placement =
                        RigidPlacement::try_from(frame).map_err(|e| batch_error(address, e))?;
                }
            }
            // Exact source placement must not collapse distinct local vertices
            // or lose more than the kernel tolerance at survey-scale offsets.
            let mut world_keys = BTreeSet::new();
            let origin = body.placement.frame().origin;
            for v in &body.vertices {
                let d = body
                    .placement
                    .world_vector(v.position)
                    .map_err(|e| batch_error(address, e))?;
                let mut key = [0u64; 3];
                for (i, (a, b)) in [(origin.x, d.x), (origin.y, d.y), (origin.z, d.z)]
                    .into_iter()
                    .enumerate()
                {
                    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
                    let sum = large + small;
                    if !sum.is_finite() || (small - (sum - large)).abs() > 1e-9 {
                        return Err(batch_error(
                            address,
                            "placed vertex coordinate loses precision",
                        ));
                    }
                    key[i] = if sum == 0. { 0 } else { sum.to_bits() };
                }
                if !world_keys.insert(key) {
                    return Err(batch_error(address, "placed source vertices alias"));
                }
            }
            validate(&body, 1e-9).map_err(|e| batch_error(address, e))?;
            self.sources.push(SkpBatchBodySource {
                body: id,
                path: path.clone(),
                vertices,
                edges,
                faces,
            });
            self.bodies.push(body);
        } else if definition.instances.is_empty() {
            return Err(batch_error(address, "empty reachable component"));
        }
        let mut siblings = BTreeSet::new();
        for inst in &definition.instances {
            let key = match inst.source_id {
                Some(id) => format!("i{id}"),
                None => format!("s{}", inst.source_index),
            };
            if !siblings.insert(key.clone()) {
                return Err(batch_error(
                    address,
                    "ambiguous duplicate sibling occurrence ID",
                ));
            }
            let child = format!("{address}/{key}");
            let def = self
                .doc
                .definitions
                .get(&inst.definition)
                .ok_or_else(|| batch_error(&child, "missing definition"))?;
            let world = match pose {
                BatchPose::Architectural(affine) => BatchPose::Architectural(
                    occurrence::Affine::from_instance(inst)
                        .and_then(|a| affine.compose(a))
                        .map_err(|e| batch_error(&child, e))?,
                ),
                BatchPose::Cardinal(pose) => {
                    let relative = inst
                        .cardinal_frame(self.allow_reflection)
                        .map_err(|e| batch_error(&child, e))?;
                    BatchPose::Cardinal(
                        compose_cardinal(pose, relative, self.allow_reflection)
                            .map_err(|e| batch_error(&child, e))?,
                    )
                }
            };
            path.push(SkpBatchOccurrence {
                definition: inst.definition,
                source_id: inst.source_id,
                source_index: inst.source_index,
                name: inst.name.clone(),
                is_group: inst.is_group
                    || (matches!(pose, BatchPose::Architectural(_)) && def.is_group),
            });
            self.visit(def, &child, world, path)?;
            path.pop();
        }
        Ok(())
    }
}

/// A stateless, ordered import plan for a host that decodes files in a
/// different process from the kernel session. Each source row refers to
/// the body at the same index. No IDs, revision or history have been allocated.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpPreparedBatch {
    pub bodies: Vec<BrepBodyV2>,
    pub sources: Vec<SkpBatchBodySource>,
}

/// Counts reachable occurrences, not merely bodies. A group with loose
/// geometry and three children is counted once rather than four times.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpOccurrenceStatistics {
    pub group_occurrences: usize,
    pub component_occurrences: usize,
    pub occurrences_by_definition: BTreeMap<SkpSourceId, usize>,
    /// Placements in excess of the first placement of each reached definition.
    pub reused_occurrences: usize,
}

impl SkpPreparedBatch {
    pub fn occurrence_statistics(&self) -> SkpOccurrenceStatistics {
        let mut stats = SkpOccurrenceStatistics::default();
        // A compact trie keyed by the stable immediate-parent address.
        let mut addresses = BTreeMap::new();
        for source in &self.sources {
            let mut parent = 0;
            for item in &source.path {
                let next = addresses.len() + 1;
                parent = *addresses
                    .entry((parent, item.source_id, item.source_index))
                    .or_insert_with(|| {
                        if item.is_group {
                            stats.group_occurrences += 1
                        } else {
                            stats.component_occurrences += 1
                        }
                        let uses = stats
                            .occurrences_by_definition
                            .entry(item.definition)
                            .or_default();
                        if *uses != 0 {
                            stats.reused_occurrences += 1
                        }
                        *uses += 1;
                        next
                    });
            }
        }
        stats
    }
}

/// Strict native VFF-only architectural profile. The legacy cardinal APIs
/// are unchanged. This opt-in admits well-conditioned full affine occurrence
/// matrices on certified straight-edged planar shells. Nonlinear geometry,
/// unresolved diagnostics or unrepresentable precision reject the whole plan.
pub fn prepare_skp_architectural_vff_batch(
    namespace: &str,
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpPreparedBatch, SkpBatchImportError> {
    let doc = crate::inspect_skp_exact_vff(bytes, opts)?;
    if let Some(d) = doc.diagnostics.first() {
        return Err(batch_error("root", format!("source diagnostic: {d:?}")));
    }
    if !doc.root.complete_source_geometry
        || doc
            .definitions
            .values()
            .any(|d| !d.complete_source_geometry)
    {
        return Err(batch_error("root", "incomplete source geometry"));
    }
    prepare_batch(namespace, &doc, opts, false, true)
}

/// Native VFF architectural plan and one atomic kernel transaction. No body
/// IDs/revision/history are allocated before every placed component validates.
pub fn import_skp_architectural_vff_batch_at(
    session: &mut KernelSessionV2,
    expected_revision: u64,
    namespace: &str,
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpBatchReceipt, SkpBatchImportError> {
    if expected_revision != session.revision() {
        return Err(KernelSessionErrorV2::StaleRevision {
            expected: expected_revision,
            actual: session.revision(),
        }
        .into());
    }
    let plan = prepare_skp_architectural_vff_batch(namespace, bytes, opts)?;
    let change = session.import_bodies_atomic_at(expected_revision, plan.bodies)?;
    Ok(SkpBatchReceipt {
        change,
        sources: plan.sources,
    })
}

/// Prepare exact component bodies without any session, process-global state
/// or scene mutation. A split host can encode each body in Rust as strict
/// v2 JSON, then send all archives to the owning session in one batch.
pub fn prepare_skp_exact_batch(
    namespace: &str,
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpPreparedBatch, SkpBatchImportError> {
    if namespace.len() > 256
        || namespace.trim().is_empty()
        || namespace.chars().any(char::is_control)
    {
        return Err(batch_error("root", "invalid or oversized import namespace"));
    }
    let doc = import_skp_exact_bytes(bytes, opts)?;
    prepare_skp_exact_batch_from_doc(namespace, &doc, opts, false)
}

pub(crate) fn prepare_skp_exact_batch_from_doc(
    namespace: &str,
    doc: &SkpExactImport,
    opts: &SkpImportOptions,
    allow_reflection: bool,
) -> Result<SkpPreparedBatch, SkpBatchImportError> {
    prepare_batch(namespace, doc, opts, allow_reflection, false)
}
fn prepare_batch(
    namespace: &str,
    doc: &SkpExactImport,
    opts: &SkpImportOptions,
    allow_reflection: bool,
    architectural: bool,
) -> Result<SkpPreparedBatch, SkpBatchImportError> {
    if namespace.len() > 256
        || namespace.trim().is_empty()
        || namespace.chars().any(char::is_control)
    {
        return Err(batch_error("root", "invalid or oversized import namespace"));
    }
    let mut plan = BatchPlan {
        allow_reflection,
        doc,
        opts,
        vertices: 0,
        faces: 0,
        work: 0,
        bodies: vec![],
        sources: vec![],
    };
    let identity = if architectural {
        BatchPose::Architectural(occurrence::Affine::from_plane(Plane::xy()))
    } else {
        BatchPose::Cardinal(Plane::xy())
    };
    // Length-prefix the namespace so slashes/ID-like names cannot alias a path.
    plan.visit(
        &doc.root,
        &format!("skp:{}:{namespace}", namespace.len()),
        identity,
        &mut Vec::new(),
    )?;
    Ok(SkpPreparedBatch {
        bodies: plan.bodies,
        sources: plan.sources,
    })
}

/// Import all reachable exact solids into one revision and one Undo item.
/// Callers supply a stable, document-unique namespace per import. Unplaced
/// definitions are not scene entities. A filtered/open/unsupported component,
/// ambiguous source address, stale revision or previously allocated ID
/// rejects the entire batch; no temporary entities are inserted.
pub fn import_skp_exact_batch_at(
    session: &mut KernelSessionV2,
    expected_revision: u64,
    namespace: &str,
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpBatchReceipt, SkpBatchImportError> {
    if expected_revision != session.revision() {
        return Err(KernelSessionErrorV2::StaleRevision {
            expected: expected_revision,
            actual: session.revision(),
        }
        .into());
    }
    let plan = prepare_skp_exact_batch(namespace, bytes, opts)?;
    let change = session.import_bodies_atomic_at(expected_revision, plan.bodies)?;
    Ok(SkpBatchReceipt {
        change,
        sources: plan.sources,
    })
}

#[cfg(test)]
#[path = "exact_batch_tests.rs"]
mod batch_tests;

#[cfg(test)]
#[path = "exact_occurrence_tests.rs"]
mod architecture_occurrence_tests;
