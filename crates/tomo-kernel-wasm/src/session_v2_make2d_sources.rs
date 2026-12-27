//! Read-only Make2D source inventory. Geometry is borrowed from the pinned
//! document. Occurrence matrices are used only for projection; shared members
//! are never materialized as new document entities.
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{BoundingBox, Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentObjectModeV2, DocumentOwnerV2},
    spatial_bounds::entity_bounds,
    BrepBodyV2, Curve3D,
};

pub(super) type Mat = [[f64; 4]; 4];
const IDENTITY: Mat = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
fn frame(p: Plane) -> Mat {
    [
        [p.x_axis.x, p.y_axis.x, p.normal.x, p.origin.x],
        [p.x_axis.y, p.y_axis.y, p.normal.y, p.origin.y],
        [p.x_axis.z, p.y_axis.z, p.normal.z, p.origin.z],
        [0., 0., 0., 1.],
    ]
}
fn product(a: Mat, b: Mat) -> Mat {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}
fn point(m: Mat, v: Vec3) -> Vec3 {
    let row = |i: usize| m[i][0] * v.x + m[i][1] * v.y + m[i][2] * v.z + m[i][3];
    Vec3::new(row(0), row(1), row(2))
}

pub(super) struct Sources<'a> {
    pub bodies: Vec<(String, &'a BrepBodyV2, Mat)>,
    pub curves: Vec<(String, &'a Curve3D, Mat)>,
    pub skipped: usize,
    pub source_layers: BTreeMap<String, String>,
    pub bounds: BoundingBox,
}
impl<'a> Sources<'a> {
    fn add(
        &mut self,
        key: String,
        e: &'a KernelEntityV2,
        definition_to_world: Mat,
        layer: Option<String>,
    ) {
        if let Some(layer) = layer {
            if !matches!(e, KernelEntityV2::Point { .. }) {
                self.source_layers.insert(key.clone(), layer);
            }
        }
        let (m, verts) = match e {
            KernelEntityV2::Body { body } => {
                let m = product(definition_to_world, frame(body.placement.frame()));
                self.bodies.push((key, body, m));
                (m, Some(&body.vertices))
            }
            KernelEntityV2::Curve { curve, .. } => {
                self.curves.push((key, curve, definition_to_world));
                (definition_to_world, None)
            }
            KernelEntityV2::Point { .. } => {
                self.skipped += 1;
                return;
            }
        };
        // entity_bounds is already in definition coordinates (including the
        // entity's own placement). Only apply the *outer* instance factors here.
        if let Some(aabb) = entity_bounds(e) {
            let [x, y, z] = aabb.min;
            let [u, v, w] = aabb.max;
            for x in [x, u] {
                for y in [y, v] {
                    for z in [z, w] {
                        self.bounds
                            .expand(point(definition_to_world, Vec3::new(x, y, z)));
                    }
                }
            }
        } else if let Some(vertices) = verts {
            for v in vertices {
                self.bounds.expand(point(m, v.position));
            }
        }
    }
}

pub(super) fn resolve<'a>(
    s: &'a KernelSessionV2,
    ids: Option<&[String]>,
) -> Result<Sources<'a>, String> {
    let mut result = Sources {
        bodies: vec![],
        curves: vec![],
        skipped: 0,
        source_layers: BTreeMap::new(),
        bounds: BoundingBox::empty(),
    };
    let explicit = ids.is_some();
    let original: BTreeSet<&str> = ids.unwrap_or_default().iter().map(String::as_str).collect();
    let mut wanted = original.clone();
    let mut matched = BTreeSet::new();
    let Some(graph) = s.document_graph() else {
        for (id, e) in s.entities() {
            if !explicit || wanted.contains(id.0.as_str()) {
                matched.insert(id.0.as_str());
                result.add(id.0.clone(), e, IDENTITY, None);
            }
        }
        result.skipped += original.difference(&matched).count();
        return Ok(result);
    };
    let groups: BTreeMap<_, _> = graph.groups.iter().map(|g| (g.id.0.as_str(), g)).collect();
    let mut queue: Vec<_> = wanted.iter().copied().collect();
    while let Some(id) = queue.pop() {
        if let Some(g) = groups.get(id) {
            matched.insert(id);
            for x in &g.members {
                if wanted.insert(&x.0) {
                    queue.push(x.0.as_str());
                }
            }
        }
    }
    let layers: BTreeMap<_, _> = graph.layers.iter().map(|l| (&l.id, l)).collect();
    let visible = |id, mode| {
        if mode == DocumentObjectModeV2::Hidden {
            return false;
        }
        let mut next = Some(id);
        while let Some(i) = next {
            let Some(l) = layers.get(i) else {
                return false;
            };
            if !l.visible {
                return false;
            }
            next = l.parent.as_ref();
        }
        true
    };
    let layer_name = |id| {
        let mut parts = vec![];
        let mut next = Some(id);
        while let Some(i) = next {
            let Some(l) = layers.get(i) else {
                break;
            };
            parts.push(l.name.as_str());
            next = l.parent.as_ref();
        }
        parts.reverse();
        parts.join("::")
    };
    let objects: BTreeMap<_, _> = graph.objects.iter().map(|o| (&o.id, o)).collect();
    let instances: BTreeMap<_, _> = graph.instances.iter().map(|i| (&i.id, i)).collect();
    let definitions: BTreeMap<_, _> = graph.definitions.iter().map(|d| (&d.id, d)).collect();
    let mut attached = BTreeSet::new();
    for o in &graph.objects {
        if let DocumentGeometryV2::SessionEntity { id } = &o.geometry {
            attached.insert(id);
            let keys = [o.id.0.as_str(), id.0.as_str()];
            if explicit && !keys.iter().any(|k| wanted.contains(k)) {
                continue;
            }
            matched.extend(keys);
            if !visible(&o.layer, o.mode) {
                if explicit {
                    result.skipped += 1;
                }
                continue;
            }
            let e = s.entity(id).ok_or(
                "A document object has no source geometry; reopen the model and try Make2D again.",
            )?;
            result.add(id.0.clone(), e, IDENTITY, Some(layer_name(&o.layer)));
        }
    }
    // Native checkpoints may also contain unbound loose bodies/curves
    // (e.g. an imported graph followed by ordinary primitive authoring).
    for (id, e) in s.entities() {
        if !attached.contains(id) && (!explicit || wanted.contains(id.0.as_str())) {
            matched.insert(id.0.as_str());
            result.add(id.0.clone(), e, IDENTITY, None);
        }
    }
    for i in graph
        .instances
        .iter()
        .filter(|i| matches!(i.owner, DocumentOwnerV2::Model))
    {
        if explicit && !wanted.contains(i.id.0.as_str()) {
            continue;
        }
        matched.insert(i.id.0.as_str());
        if !visible(&i.layer, i.mode) {
            if explicit {
                result.skipped += 1;
            }
            continue;
        }
        // Walk the already validated definition DAG using its original affine
        // factors. This is a derived drawing, not a claim that the determinant
        // sign or the composed world matrix has an exact binary64 certificate.
        let mut todo = vec![(&i.id, IDENTITY, std::rc::Rc::<str>::from(""))];
        let (mut leaves, mut visits) = (0usize, 0usize);
        while let Some((id, parent, prefix)) = todo.pop() {
            visits += 1;
            let path = if prefix.is_empty() {
                id.0.clone()
            } else {
                format!("{prefix}/{}", id.0)
            };
            if let Some(node) = instances.get(id) {
                if !visible(&node.layer, node.mode) {
                    if explicit {
                        result.skipped += 1;
                    }
                    continue;
                }
                let members = &definitions
                    .get(&node.definition)
                    .ok_or("The instance's native definition is missing.")?
                    .members;
                // Preserve the native occurrence expansion resource contract.
                if visits + todo.len() + members.len() > 32_768 {
                    return Err("The occurrence exceeds its drawing traversal budget; draw a smaller group of instances.".into());
                }
                let transform = product(parent, node.metre_transform);
                let prefix = std::rc::Rc::<str>::from(path);
                for member in members.iter().rev() {
                    todo.push((member, transform, prefix.clone()));
                }
            } else {
                let object = objects
                    .get(id)
                    .ok_or("A member is missing from the native block definition.")?;
                if !visible(&object.layer, object.mode) {
                    if explicit {
                        result.skipped += 1;
                    }
                    continue;
                }
                let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry else {
                    return Err("The instance refers to a non-definition object; reopen the model and try again.".into());
                };
                leaves += 1;
                if leaves > 4096 {
                    return Err("This instance has over 4,096 drawing members; draw a smaller group of instances.".into());
                }
                result.add(path, entity, parent, Some(layer_name(&object.layer)));
            }
        }
    }
    result.skipped += original.difference(&matched).count();
    Ok(result)
}
