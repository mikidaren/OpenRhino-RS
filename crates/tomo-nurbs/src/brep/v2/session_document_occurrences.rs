//! Bounded read-only traversal of represented native block occurrences.
//! The document graph remains the authority; no geometry is exploded or baked.
use super::{
    check_document_affine, document_affine_reversed, DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentInstanceV2,
    DocumentMaterialSourceV2, DocumentObjectV2, DocumentOwnerV2, KernelEntityV2, KernelSessionV2,
    Result, MAX_TREE_DEPTH,
};
use crate::brep::v2::{command::EntityIdV2, projection::Dyadic, BrepV2Error};
use serde::Serialize;
use std::collections::BTreeMap;
use tomo_geom::Plane;

const MAX_OCCURRENCE_LEAVES: usize = 4096;
const MAX_OCCURRENCE_STEPS: usize = 32768;
const MAX_BATCH_OCCURRENCE_LEAVES: usize = 32768;
const MAX_BATCH_OCCURRENCE_STEPS: usize = 262144;
const IDENTITY: [[f64; 4]; 4] = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];

/// One represented leaf reached through a specific root occurrence. Shared
/// definitions can appear in multiple paths; neither their IDs nor their
/// material/geometry are duplicated in the document. The two matrices map
/// canonical metre coordinates in the definition, and in the original leaf
/// geometry respectively, to world metres. Object metadata is authored
/// metadata, not an inferred effective parent material or visibility.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentOccurrenceLeafV2 {
    pub root_instance_id: DocumentIdV2,
    pub instance_path: Vec<DocumentIdV2>,
    pub definition_path: Vec<DocumentIdV2>,
    pub object_id: DocumentIdV2,
    pub entity_id: EntityIdV2,
    pub definition_to_world: [[f64; 4]; 4],
    pub geometry_to_world: [[f64; 4]; 4],
    pub orientation_reversed: bool,
    pub layer: DocumentIdV2,
    pub material: Option<DocumentIdV2>,
    pub material_source: DocumentMaterialSourceV2,
}

/// A leaf whose canonical metre transform is retained as original ordered
/// factors, not rounded into a binary64 product. For column vectors, the
/// mapping is instance_metre_transforms[0] * ... * geometry_to_definition.
/// The original object metadata and identities are the same as the flat query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentOccurrenceFactorsV2 {
    pub root_instance_id: DocumentIdV2,
    pub instance_path: Vec<DocumentIdV2>,
    pub definition_path: Vec<DocumentIdV2>,
    pub object_id: DocumentIdV2,
    pub entity_id: EntityIdV2,
    pub instance_metre_transforms: Vec<[[f64; 4]; 4]>,
    pub geometry_to_definition: [[f64; 4]; 4],
    pub orientation_reversed: bool,
    pub layer: DocumentIdV2,
    pub material: Option<DocumentIdV2>,
    pub material_source: DocumentMaterialSourceV2,
}

type ExactMatrix = [[Dyadic; 4]; 4];
fn refusal(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "resolve_document_occurrences",
        reason: reason.into(),
    }
}

fn exact_matrix(m: &[[f64; 4]; 4]) -> Result<ExactMatrix> {
    let mut out = [[Dyadic::ZERO; 4]; 4];
    for (i, row) in m.iter().enumerate() {
        for (j, &v) in row.iter().enumerate() {
            out[i][j] = Dyadic::from_f64(v)?;
        }
    }
    Ok(out)
}

fn compose(a: &ExactMatrix, b: &ExactMatrix) -> Result<ExactMatrix> {
    let mut out = [[Dyadic::ZERO; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                out[i][j] = out[i][j].add(a[i][k].mul(b[k][j])?)?;
            }
        }
    }
    Ok(out)
}

fn publish_matrix(a: &ExactMatrix) -> Result<[[f64; 4]; 4]> {
    let mut out = [[0.; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = a[i][j].to_f64().map_err(|_| {
                refusal("composed occurrence matrix is not exactly representable in binary64")
            })?;
        }
    }
    check_document_affine(&out)?;
    Ok(out)
}

fn determinant_reversed(a: &ExactMatrix) -> Result<bool> {
    let term = |i: usize, j: usize, k: usize| -> Result<Dyadic> {
        Ok(a[0][i].mul(a[1][j])?.mul(a[2][k])?)
    };
    let det = term(0, 1, 2)?
        .add(term(1, 2, 0)?)?
        .add(term(2, 0, 1)?)?
        .sub(term(0, 2, 1)?)?
        .sub(term(1, 0, 2)?)?
        .sub(term(2, 1, 0)?)?;
    if det.significand == 0 {
        return Err(refusal("composed occurrence transform is singular").into());
    }
    Ok(det.significand < 0)
}

fn body_frame(p: Plane) -> [[f64; 4]; 4] {
    [
        [p.x_axis.x, p.y_axis.x, p.normal.x, p.origin.x],
        [p.x_axis.y, p.y_axis.y, p.normal.y, p.origin.y],
        [p.x_axis.z, p.y_axis.z, p.normal.z, p.origin.z],
        [0., 0., 0., 1.],
    ]
}

struct Walk<'a> {
    graph: &'a DocumentGraphV2,
    instances: BTreeMap<&'a DocumentIdV2, &'a DocumentInstanceV2>,
    objects: BTreeMap<&'a DocumentIdV2, &'a DocumentObjectV2>,
    definitions: BTreeMap<&'a DocumentIdV2, usize>,
    instance_path: Vec<DocumentIdV2>,
    definition_path: Vec<DocumentIdV2>,
    steps: usize,
    step_limit: usize,
    limit: usize,
    leaves: Vec<DocumentOccurrenceLeafV2>,
    factors: Vec<DocumentOccurrenceFactorsV2>,
}

impl Walk<'_> {
    fn step(&mut self) -> Result<()> {
        if self.steps >= self.step_limit {
            return Err(refusal("occurrence expansion exceeds work budget").into());
        }
        self.steps += 1;
        Ok(())
    }

    fn visit(
        &mut self,
        instance: &DocumentInstanceV2,
        parent: Option<&ExactMatrix>,
        parent_reversed: bool,
    ) -> Result<()> {
        self.step()?;
        if self.instance_path.len() >= MAX_TREE_DEPTH
            || self.definition_path.contains(&instance.definition)
        {
            return Err(refusal("occurrence path exceeds depth budget or is cyclic").into());
        }
        let (composed, reversed) = if let Some(parent) = parent {
            let transform = exact_matrix(&instance.metre_transform)?;
            (Some(compose(parent, &transform)?), false)
        } else {
            // The graph admits each factor with a certified determinant sign.
            // Its sign is sufficient here: e.g. a near-cardinal rotation can
            // have determinant 1 + cos(theta)^2, whose exact numerator is too
            // wide for the bounded dyadic carrier used by flat compositions.
            // Keep every authored factor; only combine the certified parity.
            (None, parent_reversed ^ document_affine_reversed(&instance.metre_transform)?)
        };
        let index = *self
            .definitions
            .get(&instance.definition)
            .ok_or_else(|| refusal("occurrence target definition is missing"))?;
        let definition = &self.graph.definitions[index];
        self.instance_path.push(instance.id.clone());
        self.definition_path.push(definition.id.clone());
        for member in &definition.members {
            self.step()?;
            if let Some(&nested) = self.instances.get(member) {
                self.visit(nested, composed.as_ref(), reversed)?;
            } else if let Some(&object) = self.objects.get(member) {
                self.leaf(object, composed.as_ref(), reversed)?;
            } else {
                return Err(refusal("occurrence definition member is missing").into());
            }
        }
        self.instance_path.pop();
        self.definition_path.pop();
        Ok(())
    }

    fn leaf(
        &mut self,
        object: &DocumentObjectV2,
        definition: Option<&ExactMatrix>,
        reversed: bool,
    ) -> Result<()> {
        if self.leaves.len() + self.factors.len() >= self.limit {
            return Err(refusal("occurrence expansion exceeds requested leaf budget").into());
        }
        let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry else {
            return Err(refusal("occurrence leaf is not definition-owned geometry").into());
        };
        let Some(definition) = definition else {
            let geometry_to_definition = match entity.as_ref() {
                KernelEntityV2::Body { body } => body_frame(body.placement.frame()),
                KernelEntityV2::Curve { .. } | KernelEntityV2::Point { .. } => IDENTITY,
            };
            // These are exact original graph factors; no general composed
            // matrix (even in the bounded exact carrier) is needed here.
            let instance_metre_transforms = self
                .instance_path
                .iter()
                .map(|id| {
                    self.instances
                        .get(id)
                        .map(|i| i.metre_transform)
                        .ok_or_else(|| refusal("occurrence path instance missing").into())
                })
                .collect::<Result<Vec<_>>>()?;
            self.factors.push(DocumentOccurrenceFactorsV2 {
                root_instance_id: self.instance_path[0].clone(),
                instance_path: self.instance_path.clone(),
                definition_path: self.definition_path.clone(),
                object_id: object.id.clone(),
                entity_id: entity.id(),
                instance_metre_transforms,
                geometry_to_definition,
                orientation_reversed: reversed
                    ^ determinant_reversed(&exact_matrix(&geometry_to_definition)?)?,
                layer: object.layer.clone(),
                material: object.material.clone(),
                material_source: object.material_source,
            });
            return Ok(());
        };
        let geometry = match entity.as_ref() {
            KernelEntityV2::Body { body } => compose(
                definition,
                &exact_matrix(&body_frame(body.placement.frame()))?,
            )?,
            KernelEntityV2::Curve { .. } | KernelEntityV2::Point { .. } => *definition,
        };
        let definition_to_world = publish_matrix(definition)?;
        let geometry_to_world = publish_matrix(&geometry)?;
        self.leaves.push(DocumentOccurrenceLeafV2 {
            root_instance_id: self.instance_path[0].clone(),
            instance_path: self.instance_path.clone(),
            definition_path: self.definition_path.clone(),
            object_id: object.id.clone(),
            entity_id: entity.id(),
            definition_to_world,
            geometry_to_world,
            orientation_reversed: determinant_reversed(&geometry)?,
            layer: object.layer.clone(),
            material: object.material.clone(),
            material_source: object.material_source,
        });
        Ok(())
    }
}

impl KernelSessionV2 {
    /// Resolve the represented leaf paths under one top-level instance, in
    /// authored definition member order, without changing the session or
    /// projecting nested geometry into separate bodies. The query consumes
    /// already normalized metre transforms, never rescales by definition unit
    /// metadata, and rejects unrepresentable compositions atomically.
    /// Unmodeled source tables remain omitted, not silently reconstructed.
    pub fn resolve_document_occurrence_leaves(
        &self,
        root: &DocumentIdV2,
        limit: usize,
    ) -> Result<Vec<DocumentOccurrenceLeafV2>> {
        Ok(self
            .occurrence_walk(std::slice::from_ref(root), limit, false, false)?
            .leaves)
    }

    /// Return exact original transform factors for a represented occurrence.
    /// Unlike the flattened query, no composed binary64 matrix is claimed.
    pub fn resolve_document_occurrence_factors(
        &self,
        root: &DocumentIdV2,
        limit: usize,
    ) -> Result<Vec<DocumentOccurrenceFactorsV2>> {
        Ok(self
            .occurrence_walk(std::slice::from_ref(root), limit, true, false)?
            .factors)
    }

    /// Resolve multiple model-owned roots using a single graph index. Output
    /// follows the supplied root order (including repeated roots) and authored
    /// member order within each root. The total leaf and work budgets cover
    /// the entire batch, not each root. Like the single-root query, this
    /// returns no partial result if any root or exact composition fails.
    pub fn resolve_document_occurrence_leaves_batch(
        &self,
        roots: &[DocumentIdV2],
        max_total_leaves: usize,
    ) -> Result<Vec<DocumentOccurrenceLeafV2>> {
        Ok(self
            .occurrence_walk(roots, max_total_leaves, false, true)?
            .leaves)
    }

    /// Resolve multiple model-owned roots with their exact original transform
    /// factors, using the same ordering and cumulative budgets as the flat
    /// batch query. An empty root slice on a represented document is valid.
    pub fn resolve_document_occurrence_factors_batch(
        &self,
        roots: &[DocumentIdV2],
        max_total_leaves: usize,
    ) -> Result<Vec<DocumentOccurrenceFactorsV2>> {
        Ok(self
            .occurrence_walk(roots, max_total_leaves, true, true)?
            .factors)
    }

    fn occurrence_walk(
        &self,
        roots: &[DocumentIdV2],
        limit: usize,
        factorized: bool,
        batch: bool,
    ) -> Result<Walk<'_>> {
        let (max_leaves, step_limit) = if batch {
            (MAX_BATCH_OCCURRENCE_LEAVES, MAX_BATCH_OCCURRENCE_STEPS)
        } else {
            (MAX_OCCURRENCE_LEAVES, MAX_OCCURRENCE_STEPS)
        };
        if !(1..=max_leaves).contains(&limit) {
            return Err(refusal(if batch {
                "invalid batch occurrence leaf budget (1..=32768)"
            } else {
                "invalid occurrence leaf budget (1..=4096)"
            })
            .into());
        }
        let graph = self
            .document_graph()
            .ok_or_else(|| refusal("session has no represented document graph"))?;
        let mut walk = Walk {
            graph,
            instances: graph.instances.iter().map(|x| (&x.id, x)).collect(),
            objects: graph.objects.iter().map(|x| (&x.id, x)).collect(),
            definitions: graph
                .definitions
                .iter()
                .enumerate()
                .map(|(i, x)| (&x.id, i))
                .collect(),
            instance_path: Vec::new(),
            definition_path: Vec::new(),
            steps: 0,
            step_limit,
            limit,
            leaves: Vec::new(),
            factors: Vec::new(),
        };
        let identity = if factorized {
            None
        } else {
            Some(exact_matrix(&IDENTITY)?)
        };
        for root in roots {
            let selected = *walk
                .instances
                .get(root)
                .filter(|x| matches!(x.owner, DocumentOwnerV2::Model))
                .ok_or_else(|| refusal("occurrence root must be a model-owned instance"))?;
            walk.visit(selected, identity.as_ref(), false)?;
        }
        Ok(walk)
    }
}
