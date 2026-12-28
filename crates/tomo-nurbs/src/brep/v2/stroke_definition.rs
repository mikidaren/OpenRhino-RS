//! A block stroke edits direct definition leaves in their own metre frame.
//! Model objects and other occurrences never enter the stroke index.
use super::*;
use crate::brep::v2::command::KernelCommandV2;

fn local(m: [[f64; 4]; 4], p: Vec3) -> Vec3 {
    // The document validator has already certified the affine determinant.
    let col = |i| Vec3::new(m[0][i], m[1][i], m[2][i]);
    let (a, b, c, q) = (col(0), col(1), col(2), p - col(3));
    let det = a.dot(b.cross(c));
    Vec3::new(
        q.dot(b.cross(c)) / det,
        q.dot(c.cross(a)) / det,
        q.dot(a.cross(b)) / det,
    )
}

pub(super) fn apply(
    g: &mut DocumentGraphV2,
    instance: DocumentIdV2,
    id: EntityIdV2,
    object_id: DocumentIdV2,
    start: Vec3,
    end: Vec3,
) -> Result<()> {
    let root = g
        .instances
        .iter()
        .find(|i| i.id == instance)
        .ok_or_else(|| refuse("missing pencil occurrence"))?;
    check_model(root.mode, &root.owner, root.material_source)?;
    check_layer(g, &root.layer)?;
    if grouped(g, &instance) {
        return Err(refuse(
            "enter the containing group before editing its block",
        ));
    }
    let definition = root.definition.clone();
    let owner = DocumentOwnerV2::Definition {
        id: definition.clone(),
    };
    let mut scope = DocumentGraphV2 {
        schema: g.schema.clone(),
        unit_system: g.unit_system,
        metres_per_unit: g.metres_per_unit,
        layers: g.layers.clone(),
        materials: g.materials.clone(),
        objects: g
            .objects
            .iter()
            .filter(|row| row.owner == owner && !grouped(g, &row.id))
            .cloned()
            .collect(),
        source_omissions: vec![],
        instances: vec![],
        groups: vec![],
        definitions: vec![],
    };
    let mut entities = Vec::new();
    for row in &mut scope.objects {
        let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry else {
            unreachable!()
        };
        row.owner = DocumentOwnerV2::Model;
        row.mode = DocumentObjectModeV2::Normal;
        entities.push(entity.as_ref().clone());
        row.geometry = DocumentGeometryV2::SessionEntity { id: entity.id() };
    }
    let original: BTreeSet<_> = scope.objects.iter().map(|o| o.id.clone()).collect();
    let mut draft = KernelSessionV2::new("definition-pencil")?;
    draft.import_document_atomic_at(0, scope, entities)?;
    draft.execute(KernelCommandV2::SuperLine {
        id,
        start: local(root.metre_transform, start),
        end: local(root.metre_transform, end),
        layer: Some(root.layer.clone()),
        object_id: Some(object_id),
    })?;
    g.materials
        .clone_from(&draft.document_graph().unwrap().materials);
    let mut updated = BTreeMap::new();
    let mut additions = Vec::new();
    for row in &draft.document_graph().unwrap().objects {
        let DocumentGeometryV2::SessionEntity { id } = &row.geometry else {
            unreachable!()
        };
        let mut leaf = row.clone();
        leaf.owner = owner.clone();
        leaf.mode = DocumentObjectModeV2::DefinitionMember;
        leaf.geometry = DocumentGeometryV2::DefinitionEntity {
            entity: draft.entities[id].clone(),
        };
        if original.contains(&leaf.id) {
            updated.insert(leaf.id.clone(), leaf);
        } else {
            additions.push(leaf);
        }
    }
    let def = g
        .definitions
        .iter_mut()
        .find(|d| d.id == definition)
        .unwrap();
    def.members
        .retain(|key| !original.contains(key) || updated.contains_key(key));
    def.members.extend(additions.iter().map(|o| o.id.clone()));
    g.objects.retain_mut(|row| {
        if !original.contains(&row.id) {
            return true;
        }
        if let Some(leaf) = updated.remove(&row.id) {
            *row = leaf;
            true
        } else {
            false
        }
    });
    g.objects.extend(additions);
    Ok(())
}
