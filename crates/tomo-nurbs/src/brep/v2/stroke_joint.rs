//! SketchUp: a free edge meeting an internal divider has three incident
//! faces. Keep the two manifold shells independent but move their seam as
//! one edit. Re-derive incidence from the exact, placed topology on reopen.
use super::super::session_batch_types::BatchTransformV2;
use super::*;
use crate::brep::v2::{
    command::SubobjectTargetV2 as Target, edit_subobject::target_body, Edge, ShellKind, VertexId,
};

fn endpoints(b: &BrepBodyV2, e: &Edge) -> Result<[Vec3; 2]> {
    let at = |id: &VertexId| {
        b.placement
            .world_point(b.vertices.iter().find(|v| &v.id == id).unwrap().position)
            .map_err(BrepV2Error::from)
    };
    Ok([at(&e.start)?, at(&e.end)?])
}
fn paired(b: &BrepBodyV2, e: &Edge) -> bool {
    b.coedges.iter().any(|c| c.edge == e.id && c.twin.is_some())
}
fn open(b: &BrepBodyV2) -> bool {
    matches!(&b.shells[..],[s] if s.kind==ShellKind::Open)
        && b.faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
}

impl KernelSessionV2 {
    fn joint_peers(&self, target: &Target) -> Result<BTreeMap<EntityIdV2, Target>> {
        let id = target_body(target);
        let source = self.body(id)?;
        let mut peers = BTreeMap::new();
        if !open(source) {
            return Ok(peers);
        }
        let binding = if let Some(g) = self.document_graph() {
            let Some(row)=g.objects.iter().find(|r|matches!(&r.geometry,session_document::DocumentGeometryV2::SessionEntity{id:key} if key==id)) else{return Ok(peers)};
            layer::Binding::read(self, Some(row.layer.clone()), Some(row.id.clone()))?
        } else {
            None
        };
        if binding.as_ref().is_some_and(|b| !b.mergeable.contains(id)) {
            return Ok(peers);
        }
        let mut seams = vec![];
        for edge in &source.edges {
            let selected = match target {
                Target::Vertex { vertex, .. } => vertex == &edge.start || vertex == &edge.end,
                Target::Edge { edge: key, .. } => key == &edge.id,
                Target::Face { .. } => false,
            };
            if selected && matches!(edge.curve, Curve3D::Line { .. }) {
                seams.push((edge, endpoints(source, edge)?, paired(source, edge)));
            }
        }
        let Some((_, [a, b], _)) = seams.first() else {
            return Ok(peers);
        };
        for key in scope::connected(self, binding.as_ref(), *a, *b)? {
            if &key == id
                || binding
                    .as_ref()
                    .is_some_and(|b| !b.mergeable.contains(&key))
            {
                continue;
            }
            let Some(body) = self.entities[&key].body().filter(|b| open(b)) else {
                continue;
            };
            for edge in &body.edges {
                if !matches!(edge.curve, Curve3D::Line { .. }) {
                    continue;
                }
                let [p, q] = endpoints(body, edge)?;
                for (original, [a, b], internal) in &seams {
                    let same = (p - *a).length() <= T && (q - *b).length() <= T;
                    let reversed = (p - *b).length() <= T && (q - *a).length() <= T;
                    if !(same || reversed) || *internal == paired(body, edge) {
                        continue;
                    }
                    let next = match target {
                        Target::Vertex { vertex, .. } => Target::Vertex {
                            body: key.clone(),
                            vertex: if (vertex == &original.start) == same {
                                edge.start.clone()
                            } else {
                                edge.end.clone()
                            },
                        },
                        _ => Target::Edge {
                            body: key.clone(),
                            edge: edge.id.clone(),
                        },
                    };
                    peers.insert(key.clone(), next);
                }
            }
        }
        Ok(peers)
    }
    pub(in crate::brep::v2::session) fn prepare_pencil_move(
        &self,
        target: Target,
        world_displacement: Vec3,
    ) -> Result<Option<EntityEdit>> {
        let transform = BatchTransformV2::Move { world_displacement };
        let peers = self.joint_peers(&target)?;
        let mut records = Vec::new();
        for target in std::iter::once(target).chain(peers.into_values()) {
            let Some(edit) = self.prepare(KernelCommandV2::TransformSubobject {
                target,
                transform: transform.clone(),
            })?
            else {
                return Ok(None);
            };
            records.extend(edit.records);
        }
        self.finish_batch(records, None)
    }
}
