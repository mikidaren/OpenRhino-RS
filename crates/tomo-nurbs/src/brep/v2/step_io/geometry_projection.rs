//! Explicit geometry-only STEP exchange of native occurrence leaves.
//! This temporary graph is not an assembly, and is never installed in the
//! authored session. No display mesh or approximation is involved.
use super::workbench::{new_id, wire_part};
use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    measure,
    session::KernelSessionV2,
    session_document::*,
    spatial_bounds, transform,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepGeometryProjection {
    pub links_preserved: bool,
    pub linked_definitions: usize,
    pub root_instances: usize,
    pub occurrence_leaves: usize,
    pub exported_occurrence_leaves: usize,
    pub exported_loose_objects: usize,
    pub occurrences: Vec<StepProjectedOccurrence>,
    pub omitted: Vec<StepProjectionOmission>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepProjectedOccurrence {
    pub root_instance: String,
    pub instance_path: Vec<String>,
    pub source_object: String,
    pub entity_id: String,
    pub geometry_to_world: [[f64; 4]; 4],
    pub bounds_m: Option<[[f64; 3]; 2]>,
    pub volume_m3: Option<f64>,
    pub centroid_m: Option<[f64; 3]>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepProjectionOmission {
    pub entity_id: String,
    pub reason: String,
}

fn frame(m: [[f64; 4]; 4]) -> R<RigidPlacement> {
    let p = Vec3::new(m[0][3], m[1][3], m[2][3]);
    let v = |i| Vec3::new(m[0][i], m[1][i], m[2][i]);
    RigidPlacement::try_from(Plane{origin:p,x_axis:v(0),y_axis:v(1),normal:v(2)})
        .map_err(|_|err("Occurrence requires a representable orientation-preserving rigid placement for STEP geometry export."))
}
fn world_frame(p: Plane, t: RigidPlacement) -> R<Plane> {
    Ok(Plane {
        origin: t.world_point(p.origin)?,
        x_axis: t.world_vector(p.x_axis)?,
        y_axis: t.world_vector(p.y_axis)?,
        normal: t.world_vector(p.normal)?,
    })
}
fn place_entity(
    source: &KernelEntityV2,
    id: EntityIdV2,
    definition: [[f64; 4]; 4],
    geometry: [[f64; 4]; 4],
) -> R<KernelEntityV2> {
    Ok(match source {
        KernelEntityV2::Body { body } => {
            let mut b = transform::copy_body(body, BodyId(id.0), 1e-9)?.body;
            b.placement = frame(geometry)?;
            super::super::validate::validate(&b, 1e-9)?;
            KernelEntityV2::Body { body: b }
        }
        KernelEntityV2::Point { point, .. } => KernelEntityV2::Point {
            id,
            point: frame(definition)?.world_point(*point)?,
        },
        KernelEntityV2::Curve { curve, .. } => {
            let t = frame(definition)?;
            let mut curve = curve.clone();
            match &mut curve {
                Curve3D::Line { start, end } => {
                    *start = t.world_point(*start)?;
                    *end = t.world_point(*end)?;
                }
                Curve3D::Arc { frame, .. }
                | Curve3D::Circle { frame, .. }
                | Curve3D::Ellipse { frame, .. } => *frame = world_frame(*frame, t)?,
                Curve3D::NurbsCurve { curve } => {
                    for p in &mut curve.control_points {
                        p.pos = t.world_point(p.pos)?;
                    }
                }
            }
            KernelEntityV2::Curve { id, curve }
        }
    })
}
/// Standard STEP planes have no finite rectangular UV extent. They are
/// bounded by their actual oriented loops. An authored extrusion can retain
/// a redundant UV box one ULP larger than its exact pcurves (e.g. 0.8 versus
/// 0.7999999999999998). Within this explicitly geometry-only route, accept
/// the reader's canonical rectangular metadata only when every other native
/// record, including the complete trims, support planes, topology, and world
/// placement, is IDENTICAL. Do not relax the normal lossless STEP writer.
fn project_planar_domain(body: &BrepBodyV2, schema: StepSchema) -> R<BrepBodyV2> {
    let read = read_step(&super::writer::encode_step(body, schema)?)?;
    let mut canonical = body.clone();
    for face in &mut canonical.faces {
        if matches!(face.surface, Surface3D::Plane { .. }) && face.outer_loop.is_some() {
            let other = read
                .faces
                .iter()
                .find(|f| f.id == face.id)
                .ok_or_else(|| err("Missing projected STEP face."))?;
            face.domain = other.domain;
        }
    }
    check(
        canonical == read,
        "STEP projection would change actual geometry or topology.",
    )?;
    // Check the canonical record through the *strict* existing writer, not
    // just encode_step; ensure this is a lossless fixed point.
    write_step(&canonical, schema)?;
    Ok(canonical)
}
fn admitted(entity: &KernelEntityV2, schema: StepSchema) -> R<KernelEntityV2> {
    match entity {
        KernelEntityV2::Body { body } => match write_step(body, schema) {
            Ok(_) => Ok(entity.clone()),
            Err(original) => project_planar_domain(body, schema)
                .map(|body| KernelEntityV2::Body { body })
                .map_err(|_| original),
        },
        _ => wire_part(entity, schema).map(|_| entity.clone()),
    }
}
fn visible(g: &DocumentGraphV2, layer: &DocumentIdV2) -> bool {
    let mut k = Some(layer);
    while let Some(id) = k {
        let Some(row) = g.layers.iter().find(|l| &l.id == id) else {
            return false;
        };
        if !row.visible {
            return false;
        }
        k = row.parent.as_ref();
    }
    true
}

/// Annotate the actual STEP file as independent geometry, not an assembly.
fn projection_header(bytes: Vec<u8>) -> R<Vec<u8>> {
    let text =
        String::from_utf8(bytes).map_err(|_| err("STEP geometry projection text is not UTF-8."))?;
    Ok(text.replacen("FILE_DESCRIPTION(('Exact document geometry'),'2;1');",
        "FILE_DESCRIPTION(('Exact geometry-only projection; linked Block identities not preserved'),'2;1');",1).into_bytes())
}

/// Each represented rigid occurrence becomes a distinct standard STEP
/// product in world coordinates. Report exactly what was not represented.
pub fn write_workbench_step_geometry(
    session: &KernelSessionV2,
    schema: StepSchema,
) -> R<(Vec<u8>, StepGeometryProjection)> {
    let Some(source) = session.document_graph() else {
        return Ok((
            projection_header(super::write_workbench_step(session, schema)?)?,
            StepGeometryProjection {
                links_preserved: false,
                linked_definitions: 0,
                root_instances: 0,
                occurrence_leaves: 0,
                exported_occurrence_leaves: 0,
                exported_loose_objects: session.entities().count(),
                occurrences: vec![],
                omitted: vec![],
            },
        ));
    };
    let roots: Vec<_> = source
        .instances
        .iter()
        .filter(|i| i.owner == DocumentOwnerV2::Model)
        .collect();
    let mut report = StepGeometryProjection {
        links_preserved: false,
        linked_definitions: source.definitions.len(),
        root_instances: roots.len(),
        occurrence_leaves: 0,
        exported_occurrence_leaves: 0,
        exported_loose_objects: 0,
        occurrences: vec![],
        omitted: vec![],
    };
    let mut graph = source.clone();
    graph.definitions.clear();
    graph.instances.clear();
    graph.objects.clear();
    let mut used: BTreeSet<String> = source
        .layers
        .iter()
        .map(|x| x.id.0.clone())
        .chain(source.materials.iter().map(|x| x.id.0.clone()))
        .chain(source.groups.iter().map(|x| x.id.0.clone()))
        .chain(source.objects.iter().map(|x| x.id.0.clone()))
        .chain(source.instances.iter().map(|x| x.id.0.clone()))
        .chain(source.definitions.iter().map(|x| x.id.0.clone()))
        .collect();
    let mut next = 1u64;
    let mut entities = Vec::new();
    let mut members = BTreeMap::<DocumentIdV2, Vec<DocumentIdV2>>::new();
    for object in source
        .objects
        .iter()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
    {
        let DocumentGeometryV2::SessionEntity { id } = &object.geometry else {
            continue;
        };
        let Some(entity) = session.entity(id) else {
            return Err(err("Missing native STEP model object."));
        };
        match admitted(entity, schema) {
            Ok(projected) => {
                graph.objects.push(object.clone());
                entities.push(projected);
                members.insert(object.id.clone(), vec![object.id.clone()]);
                report.exported_loose_objects += 1;
            }
            Err(e) => report.omitted.push(StepProjectionOmission {
                entity_id: id.0.clone(),
                reason: e.to_string(),
            }),
        }
    }
    for root in roots {
        let leaves = match session.resolve_document_occurrence_leaves(&root.id, 4096) {
            Ok(v) => v,
            Err(e) => {
                report.omitted.push(StepProjectionOmission {
                    entity_id: root.id.0.clone(),
                    reason: e.to_string(),
                });
                continue;
            }
        };
        report.occurrence_leaves += leaves.len();
        for leaf in leaves {
            let object = source
                .objects
                .iter()
                .find(|o| o.id == leaf.object_id)
                .ok_or_else(|| err("Missing native STEP occurrence member."))?;
            let DocumentGeometryV2::DefinitionEntity {
                entity: source_entity,
            } = &object.geometry
            else {
                return Err(err("Invalid native STEP occurrence leaf."));
            };
            let path = format!("{}/{}", root.id.0, leaf.object_id.0);
            if !visible(source, &object.layer)
                || leaf.instance_path.iter().any(|id| {
                    source
                        .instances
                        .iter()
                        .find(|i| &i.id == id)
                        .is_none_or(|i| {
                            i.mode == DocumentObjectModeV2::Hidden || !visible(source, &i.layer)
                        })
                })
            {
                report.omitted.push(StepProjectionOmission {
                    entity_id: path,
                    reason: "Hidden occurrence not included in visible geometry projection.".into(),
                });
                continue;
            }
            let id = new_id(&mut used, &mut next, None);
            let entity_id = EntityIdV2(format!("step-occurrence-{}", id.0));
            let entity = match place_entity(
                source_entity,
                entity_id.clone(),
                leaf.definition_to_world,
                leaf.geometry_to_world,
            )
            .and_then(|e| admitted(&e, schema))
            {
                Ok(e) => e,
                Err(e) => {
                    report.omitted.push(StepProjectionOmission {
                        entity_id: path,
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let name = if object.name.is_empty() {
                format!("{} / {}", root.name, leaf.object_id.0)
            } else {
                format!("{} / {}", root.name, object.name)
            };
            graph.objects.push(DocumentObjectV2 {
                id: id.clone(),
                name,
                owner: DocumentOwnerV2::Model,
                mode: if root.mode == DocumentObjectModeV2::Locked {
                    DocumentObjectModeV2::Locked
                } else {
                    DocumentObjectModeV2::Normal
                },
                layer: object.layer.clone(),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity {
                    id: entity_id.clone(),
                },
            });
            members.entry(root.id.clone()).or_default().push(id);
            let m = entity
                .body()
                .and_then(|b| measure::volume_centroid(b, 1e-9).ok());
            report.occurrences.push(StepProjectedOccurrence {
                root_instance: root.id.0.clone(),
                instance_path: leaf.instance_path.into_iter().map(|id| id.0).collect(),
                source_object: leaf.object_id.0,
                entity_id: entity_id.0,
                geometry_to_world: leaf.geometry_to_world,
                bounds_m: spatial_bounds::entity_bounds(&entity).map(|b| [b.min, b.max]),
                volume_m3: m.map(|m| m.volume),
                centroid_m: m.map(|m| [m.centroid.x, m.centroid.y, m.centroid.z]),
            });
            report.exported_occurrence_leaves += 1;
            entities.push(entity);
        }
    }
    // Preserve representable top-level group membership without dangling
    // instance references. Linked definitions are deliberately absent.
    let groups: BTreeSet<_> = graph.groups.iter().map(|g| g.id.clone()).collect();
    for g in &mut graph.groups {
        g.members = g
            .members
            .iter()
            .flat_map(|m| {
                if groups.contains(m) {
                    vec![m.clone()]
                } else {
                    members.get(m).cloned().unwrap_or_default()
                }
            })
            .collect();
    }
    loop {
        let empty: BTreeSet<_> = graph
            .groups
            .iter()
            .filter(|g| g.members.is_empty())
            .map(|g| g.id.clone())
            .collect();
        if empty.is_empty() {
            break;
        }
        graph.groups.retain(|g| !empty.contains(&g.id));
        for g in &mut graph.groups {
            g.members.retain(|m| !empty.contains(m));
        }
    }
    let object_ids: BTreeSet<_> = graph.objects.iter().map(|o| o.id.clone()).collect();
    for m in &mut graph.materials {
        m.face_bindings.retain(|(id, _)| object_ids.contains(id));
    }
    if entities.is_empty() {
        return Err(err(
            "No native STEP-compatible geometry in the explicit projection.",
        ));
    }
    let mut scoped =
        KernelSessionV2::new("step-geometry-projection").map_err(|e| err(e.to_string()))?;
    scoped
        .execute_at(
            0,
            KernelCommandV2::ImportExchangeDocument { graph, entities },
        )
        .map_err(|e| err(e.to_string()))?;
    let bytes = projection_header(super::write_workbench_step(&scoped, schema)?)?;
    Ok((bytes, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::primitives::create_box;
    fn id(n: u64) -> DocumentIdV2 {
        DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
    }
    fn fixture() -> KernelSessionV2 {
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let box_entity = |name: &str| KernelEntityV2::Body {
            body: create_box(BodyId(name.into()), pose, 2., 3., 4.).unwrap(),
        };
        let loose = box_entity("loose");
        let layer = DocumentLayerV2 {
            id: id(1),
            name: "Walls".into(),
            parent: None,
            material: None,
            color: [127, 127, 127, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        };
        let obj = DocumentObjectV2 {
            id: id(2),
            name: "Loose".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: loose.id() },
        };
        let member = DocumentObjectV2 {
            id: id(3),
            name: "Wall".into(),
            owner: DocumentOwnerV2::Definition { id: id(4) },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: box_entity("block-wall").into(),
            },
        };
        let def = DocumentDefinitionV2 {
            id: id(4),
            name: "Wall Unit".into(),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: String::new(),
            members: vec![id(3)],
        };
        let inst = |n, x| {
            let m = [
                [1., 0., 0., x],
                [0., 1., 0., 2.],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.],
            ];
            DocumentInstanceV2 {
                id: id(n),
                name: format!("Wall {n}"),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: id(4),
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: m,
                metre_transform: m,
            }
        };
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            layers: vec![layer],
            materials: vec![],
            definitions: vec![def],
            objects: vec![obj, member],
            instances: vec![inst(5, 10.), inst(6, 20.)],
            groups: vec![DocumentGroupV2 {
                id: id(7),
                name: "Floor".into(),
                members: vec![id(2), id(5), id(6)],
            }],
        };
        let mut session = KernelSessionV2::new("step-projection").unwrap();
        session
            .execute_at(
                0,
                KernelCommandV2::ImportExchangeDocument {
                    graph,
                    entities: vec![loose],
                },
            )
            .unwrap();
        session
    }
    #[test]
    fn explicitly_projected_step_preserves_positions_but_never_claims_links() {
        let session = fixture();
        let before = session.export_checkpoint_json().unwrap();
        assert!(super::super::write_workbench_step(&session, StepSchema::Ap242).is_err());
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let (bytes, q) = write_workbench_step_geometry(&session, schema).unwrap();
            assert!(!q.links_preserved);
            assert!(
                std::str::from_utf8(&bytes)
                    .unwrap()
                    .contains("linked Block identities not preserved")
            );
            assert_eq!(q.root_instances, 2);
            assert_eq!(q.occurrence_leaves, 2);
            assert_eq!(q.exported_occurrence_leaves, 2);
            assert_eq!(q.exported_loose_objects, 1);
            assert!(q.omitted.is_empty());
            let (g, entities) = super::super::read_workbench_step(&bytes).unwrap();
            assert_eq!(entities.len(), 3);
            assert!(g.instances.is_empty() && g.definitions.is_empty());
            assert_eq!(g.groups[0].members.len(), 3);
            for occurrence in &q.occurrences {
                let e = entities
                    .iter()
                    .find(|e| e.id().0 == occurrence.entity_id)
                    .unwrap();
                let body = e.body().unwrap();
                let m = measure::volume_centroid(body, 1e-9).unwrap();
                assert_eq!(m.volume, 24.);
                let c = occurrence.centroid_m.unwrap();
                assert!(m.centroid.distance(Vec3::new(c[0], c[1], c[2])) < 1e-9);
            }
            let mut xs: Vec<_> = q
                .occurrences
                .iter()
                .map(|o| o.centroid_m.unwrap()[0])
                .collect();
            xs.sort_by(f64::total_cmp);
            assert_eq!(xs, [11., 21.]);
            assert_eq!(session.export_checkpoint_json().unwrap(), before);
        }
    }
    #[test]
    fn planar_face_domain_metadata_does_not_change_trimmed_wall_geometry() {
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let tight = create_box(BodyId("decimal-wall".into()), pose, 0.24, 7.2, 3.).unwrap();
        let mut loose = tight.clone();
        loose.faces[0].domain.u.min -= f64::EPSILON;
        // Geometry is the same exact line/plane BRep; only the redundant
        // rectangular domain contains a tiny additional untrimmed area.
        super::super::super::validate::validate(&loose, 1e-9).unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            assert!(write_step(&loose, schema).is_err());
            assert_eq!(project_planar_domain(&loose, schema).unwrap(), tight);
        }
    }
    #[test]
    fn actual_beta_building_projection_when_supplied() {
        let Ok(path) = std::env::var("TOMO_STEP_PROJECTION_CHECKPOINT") else {
            return;
        };
        let raw = std::fs::read_to_string(path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let checkpoint = json["kernelCheckpoint"].as_str().unwrap();
        let session =
            KernelSessionV2::import_checkpoint_json("beta-step-projection", checkpoint).unwrap();
        let before = session.export_checkpoint_json().unwrap();
        let (bytes, report) = write_workbench_step_geometry(&session, StepSchema::Ap242).unwrap();
        assert_eq!(report.root_instances, 2);
        assert_eq!(report.occurrence_leaves, 4);
        assert_eq!(report.exported_occurrence_leaves, 4);
        let wall = session
            .entity(&EntityIdV2("feature_790a4366".into()))
            .unwrap()
            .body()
            .unwrap();
        let canonical = project_planar_domain(wall, StepSchema::Ap242).unwrap();
        assert_eq!(canonical.vertices, wall.vertices);
        assert_eq!(canonical.coedges, wall.coedges);
        assert_eq!(canonical.edges, wall.edges);
        assert!(
            report
                .omitted
                .iter()
                .all(|o| o.entity_id != "feature_790a4366")
        );
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        println!(
            "STEP_GEOMETRY_PROJECTION {}",
            serde_json::to_string(&report).unwrap()
        );
        if let Ok(path) = std::env::var("TOMO_STEP_PROJECTION_OUTPUT") {
            std::fs::write(path, bytes).unwrap();
        }
    }
}
