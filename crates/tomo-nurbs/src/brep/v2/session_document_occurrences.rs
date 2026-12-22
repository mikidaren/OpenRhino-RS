//! Bounded read-only traversal of represented native block occurrences.
//! The document graph remains the authority; no geometry is exploded or baked.
use super::{
    check_document_affine, DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentInstanceV2,
    DocumentMaterialSourceV2, DocumentObjectV2, DocumentOwnerV2, KernelEntityV2, KernelSessionV2,
    Result, MAX_TREE_DEPTH,
};
use crate::brep::v2::{command::EntityIdV2, projection::Dyadic, BrepV2Error};
use serde::Serialize;
use std::collections::BTreeMap;
use tomo_geom::Plane;

const MAX_OCCURRENCE_LEAVES: usize = 4096;
const MAX_OCCURRENCE_STEPS: usize = 32768;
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
    root: &'a DocumentIdV2,
    instance_path: Vec<DocumentIdV2>,
    definition_path: Vec<DocumentIdV2>,
    steps: usize,
    limit: usize,
    leaves: Vec<DocumentOccurrenceLeafV2>,
}

impl Walk<'_> {
    fn step(&mut self) -> Result<()> {
        if self.steps >= MAX_OCCURRENCE_STEPS {
            return Err(refusal("occurrence expansion exceeds work budget").into());
        }
        self.steps += 1;
        Ok(())
    }

    fn visit(&mut self, instance: &DocumentInstanceV2, parent: &ExactMatrix) -> Result<()> {
        self.step()?;
        if self.instance_path.len() >= MAX_TREE_DEPTH
            || self.definition_path.contains(&instance.definition)
        {
            return Err(refusal("occurrence path exceeds depth budget or is cyclic").into());
        }
        let composed = compose(parent, &exact_matrix(&instance.metre_transform)?)?;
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
                self.visit(nested, &composed)?;
            } else if let Some(&object) = self.objects.get(member) {
                self.leaf(object, &composed)?;
            } else {
                return Err(refusal("occurrence definition member is missing").into());
            }
        }
        self.instance_path.pop();
        self.definition_path.pop();
        Ok(())
    }

    fn leaf(&mut self, object: &DocumentObjectV2, definition: &ExactMatrix) -> Result<()> {
        if self.leaves.len() >= self.limit {
            return Err(refusal("occurrence expansion exceeds requested leaf budget").into());
        }
        let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry else {
            return Err(refusal("occurrence leaf is not definition-owned geometry").into());
        };
        let geometry = match entity {
            KernelEntityV2::Body { body } => compose(
                definition,
                &exact_matrix(&body_frame(body.placement.frame()))?,
            )?,
            KernelEntityV2::Curve { .. } | KernelEntityV2::Point { .. } => *definition,
        };
        let definition_to_world = publish_matrix(definition)?;
        let geometry_to_world = publish_matrix(&geometry)?;
        self.leaves.push(DocumentOccurrenceLeafV2 {
            root_instance_id: self.root.clone(),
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
        if !(1..=MAX_OCCURRENCE_LEAVES).contains(&limit) {
            return Err(refusal("invalid occurrence leaf budget (1..=4096)").into());
        }
        let graph = self
            .document_graph()
            .ok_or_else(|| refusal("session has no represented document graph"))?;
        let instances: BTreeMap<_, _> = graph.instances.iter().map(|x| (&x.id, x)).collect();
        let selected = *instances
            .get(root)
            .filter(|x| matches!(x.owner, DocumentOwnerV2::Model))
            .ok_or_else(|| refusal("occurrence root must be a model-owned instance"))?;
        let mut walk = Walk {
            graph,
            instances,
            objects: graph.objects.iter().map(|x| (&x.id, x)).collect(),
            definitions: graph
                .definitions
                .iter()
                .enumerate()
                .map(|(i, x)| (&x.id, i))
                .collect(),
            root,
            instance_path: Vec::new(),
            definition_path: Vec::new(),
            steps: 0,
            limit,
            leaves: Vec::new(),
        };
        walk.visit(selected, &exact_matrix(&IDENTITY)?)?;
        Ok(walk.leaves)
    }
}
