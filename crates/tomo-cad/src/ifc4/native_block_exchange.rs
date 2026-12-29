//! Explicit detached IFC geometry projection. The authoritative native model
//! retains its block graph, original topology IDs, IFC source and history.
//! Each resolved native occurrence becomes one exact B-Rep exchange object.
use super::{workbench::key, Ifc4Error};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    measure::measure,
    session::KernelSessionV2,
    session_document::{
        DocumentEditV2, DocumentGeometryV2, DocumentIdV2, DocumentMaterialSourceV2,
        DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    },
    transform::copy_body,
    validate::validate,
    workbench_exchange::export_scope,
    BodyId, BrepBodyV2, RigidPlacement, ShellKind,
};

const MAX_LEAVES: usize = 32_768;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeBlockIfcProjection {
    pub root_instance: String,
    pub instance_path: Vec<String>,
    pub source_object: String,
    pub source_body: String,
    pub export_object: String,
    pub export_body: String,
    pub geometry_to_world: [[f64; 4]; 4],
    pub instance_metre_transforms: Vec<[[f64; 4]; 4]>,
    pub geometry_to_definition: [[f64; 4]; 4],
    /// Observed binary64 composition residual against sequential original
    /// factors at every local vertex and all eight native envelope corners.
    pub max_world_placement_residual_m: f64,
    pub volume_m3: f64,
}

fn unsupported(reason: &'static str) -> Ifc4Error {
    Ifc4Error::Unsupported(reason)
}
fn invalid(reason: &'static str) -> Ifc4Error {
    Ifc4Error::Invalid(reason)
}

const PLACEMENT_TOLERANCE_M: f64 = 1e-9;

fn frame_from_matrix(m: [[f64; 4]; 4]) -> Result<RigidPlacement, Ifc4Error> {
    let column = |i: usize| Vec3::new(m[0][i], m[1][i], m[2][i]);
    RigidPlacement::try_from(Plane {
        origin: column(3),
        x_axis: column(0),
        y_axis: column(1),
        normal: column(2),
    })
    .map_err(|_| unsupported("IFC block geometry requires a proper rigid placement"))
}

fn through_factors(
    factors: &[RigidPlacement],
    mut p: Vec3,
    vector: bool,
) -> Result<Vec3, Ifc4Error> {
    // Matrix multiplication for column vectors: original root factor is
    // first in the ordered array but applied last to a local point.
    for factor in factors.iter().rev() {
        p = if vector {
            factor.world_vector(p)
        } else {
            factor.world_point(p)
        }
        .map_err(|_| invalid("non-finite native block placement"))?;
    }
    Ok(p)
}

fn compose_placement(
    instances: &[[[f64; 4]; 4]],
    geometry: [[f64; 4]; 4],
) -> Result<(RigidPlacement, [[f64; 4]; 4], Vec<RigidPlacement>), Ifc4Error> {
    let factors = instances
        .iter()
        .copied()
        .chain([geometry])
        .map(frame_from_matrix)
        .collect::<Result<Vec<_>, _>>()?;
    let frame = Plane {
        origin: through_factors(&factors, Vec3::zero(), false)?,
        x_axis: through_factors(&factors, Vec3::unit_x(), true)?,
        y_axis: through_factors(&factors, Vec3::unit_y(), true)?,
        normal: through_factors(&factors, Vec3::unit_z(), true)?,
    };
    let placement = RigidPlacement::try_from(frame)
        .map_err(|_| unsupported("composed IFC block placement is not a proper rigid frame"))?;
    let m = [
        [
            frame.x_axis.x,
            frame.y_axis.x,
            frame.normal.x,
            frame.origin.x,
        ],
        [
            frame.x_axis.y,
            frame.y_axis.y,
            frame.normal.y,
            frame.origin.y,
        ],
        [
            frame.x_axis.z,
            frame.y_axis.z,
            frame.normal.z,
            frame.origin.z,
        ],
        [0., 0., 0., 1.],
    ];
    Ok((placement, m, factors))
}

fn placement_residual(
    local: &BrepBodyV2,
    placement: RigidPlacement,
    factors: &[RigidPlacement],
) -> Result<f64, Ifc4Error> {
    let envelope = tomo_nurbs::brep::v2::spatial_bounds::body_bounds(local).ok_or_else(|| {
        unsupported("native block has no certified local envelope for IFC placement")
    })?;
    let mut worst = 0.0_f64;
    for p in local
        .vertices
        .iter()
        .map(|v| v.position)
        .chain((0..8).map(|i| {
            let v = |axis: usize| {
                if i & (1 << axis) == 0 {
                    envelope.min[axis]
                } else {
                    envelope.max[axis]
                }
            };
            Vec3::new(v(0), v(1), v(2))
        }))
    {
        let expected = through_factors(factors, p, false)?;
        let actual = placement
            .world_point(p)
            .map_err(|_| invalid("non-finite composed native block placement"))?;
        worst = worst.max(expected.distance(actual));
    }
    if !worst.is_finite() || worst > PLACEMENT_TOLERANCE_M {
        return Err(unsupported(
            "native block placement roundoff exceeds 1e-9 m",
        ));
    }
    Ok(worst)
}

/// Export-only projection. No history is applied to the source and no
/// source attachment is generated. The caller must explicitly identify that
/// IFC exchange geometry does not preserve linked Block editability.
pub fn project_native_blocks_for_ifc(
    source: &KernelSessionV2,
) -> Result<(KernelSessionV2, Vec<NativeBlockIfcProjection>), Ifc4Error> {
    let bound = export_scope(source, None, None)
        .map_err(|_| invalid("native IFC projection source scope"))?;
    let original = bound
        .document_graph()
        .ok_or_else(|| invalid("native IFC projection requires document graph"))?;
    let mut graph = original.clone();
    let root_ids: Vec<_> = original
        .instances
        .iter()
        .filter(|i| i.owner == DocumentOwnerV2::Model)
        .map(|i| i.id.clone())
        .collect();
    let leaves = bound
        .resolve_document_occurrence_factors_batch(&root_ids, MAX_LEAVES)
        .map_err(|_| {
            unsupported("native block original occurrence factors could not be resolved")
        })?;
    let objects = original
        .objects
        .iter()
        .map(|o| (&o.id, o))
        .collect::<BTreeMap<_, _>>();
    let roots = original
        .instances
        .iter()
        .filter(|i| i.owner == DocumentOwnerV2::Model)
        .map(|i| (&i.id, i))
        .collect::<BTreeMap<_, _>>();
    let overrides = source.ifc_assignments();
    let mut assignments = Vec::new();
    let mut entities = Vec::new();
    let mut projected = BTreeMap::<DocumentIdV2, Vec<DocumentIdV2>>::new();
    let mut used = original
        .layers
        .iter()
        .map(|r| r.id.0.clone())
        .chain(original.materials.iter().map(|r| r.id.0.clone()))
        .chain(original.groups.iter().map(|r| r.id.0.clone()))
        .chain(original.definitions.iter().map(|r| r.id.0.clone()))
        .chain(original.objects.iter().map(|r| r.id.0.clone()))
        .chain(original.instances.iter().map(|r| r.id.0.clone()))
        .chain(bound.entities().map(|(id, _)| id.0.clone()))
        .collect::<BTreeSet<_>>();
    graph.definitions.clear();
    graph.instances.clear();
    graph.objects.retain(|o| o.owner == DocumentOwnerV2::Model);
    for object in &graph.objects {
        let DocumentGeometryV2::SessionEntity { id } = &object.geometry else {
            return Err(invalid("model object is not a live native entity"));
        };
        entities.push(
            bound
                .entity(id)
                .ok_or_else(|| invalid("missing native loose object"))?
                .clone(),
        );
        projected.insert(object.id.clone(), vec![object.id.clone()]);
        if let Some(row) = overrides.and_then(|a| a.get(&object.id)) {
            assignments.push(row.clone());
        }
    }
    let mut root_leaf_counts = BTreeMap::<DocumentIdV2, usize>::new();
    for leaf in &leaves {
        *root_leaf_counts
            .entry(leaf.root_instance_id.clone())
            .or_default() += 1;
    }
    if root_ids.iter().any(|id| !root_leaf_counts.contains_key(id)) {
        return Err(invalid(
            "native block root has no exportable occurrence leaves",
        ));
    }
    let face_bound_objects = original
        .materials
        .iter()
        .flat_map(|m| m.face_bindings.iter().map(|(id, _)| id))
        .collect::<BTreeSet<_>>();
    let mut report = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let object = objects
            .get(&leaf.object_id)
            .ok_or_else(|| invalid("missing native block member"))?;
        let root = roots
            .get(&leaf.root_instance_id)
            .ok_or_else(|| invalid("missing native block root"))?;
        let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry else {
            return Err(invalid("native block member is not definition geometry"));
        };
        let body = entity
            .body()
            .ok_or_else(|| unsupported("IFC block member needs native B-Rep solid geometry"))?;
        if body.shells.is_empty()
            || body
                .shells
                .iter()
                .any(|shell| shell.kind == ShellKind::Open)
        {
            return Err(unsupported("IFC block member contains an open B-Rep shell"));
        }
        if face_bound_objects.contains(&leaf.object_id) {
            return Err(unsupported(
                "native block face materials require IFC per-face material export",
            ));
        }
        if leaf.orientation_reversed {
            return Err(unsupported(
                "IFC block geometry requires an orientation-preserving rigid placement",
            ));
        }
        let (placement, m, factors) =
            compose_placement(&leaf.instance_metre_transforms, leaf.geometry_to_definition)?;
        let path = leaf
            .instance_path
            .iter()
            .map(|r| r.0.as_str())
            .chain([leaf.object_id.0.as_str()])
            .collect::<Vec<_>>()
            .join("/");
        let id = (0u64..)
            .find_map(|salt| {
                let id = key("ifc-native-block-leaf", &format!("{path}/{salt}"));
                let body_id = format!("ifc-native-block:{id}");
                if used.contains(&id) || used.contains(&body_id) {
                    return None;
                }
                used.insert(id.clone());
                used.insert(body_id.clone());
                Some((DocumentIdV2(id), EntityIdV2(body_id)))
            })
            .ok_or(Ifc4Error::ResourceLimit)?;
        let (object_id, entity_id) = id;
        let mut expanded = copy_body(body, BodyId(entity_id.0.clone()), 1e-9)
            .map_err(|_| invalid("native IFC block topology copy"))?
            .body;
        // Check every original world vertex and all eight corners of the
        // certified native local envelope before assigning the flattened frame.
        expanded.placement = RigidPlacement::try_from(Plane::xy())
            .map_err(|_| invalid("invalid identity placement"))?;
        let max_world_placement_residual_m = placement_residual(&expanded, placement, &factors)?;
        expanded.placement = placement;
        validate(&expanded, 1e-9).map_err(|_| invalid("native IFC block expanded topology"))?;
        let native_volume = measure(body)
            .map_err(|_| unsupported("IFC block source volume is not certified"))?
            .volume;
        let expanded_volume = measure(&expanded)
            .map_err(|_| unsupported("IFC block projected volume is not certified"))?
            .volume;
        if native_volume <= 0.
            || (native_volume - expanded_volume).abs() > 1e-9 * native_volume.max(1.)
        {
            return Err(invalid("projected native block volume differs from source"));
        }
        let props = bound
            .document_effective_properties(&leaf.object_id, &leaf.instance_path)
            .map_err(|_| invalid("native IFC block effective properties"))?;
        let mode = if props.locked {
            DocumentObjectModeV2::Locked
        } else if !props.visible {
            DocumentObjectModeV2::Hidden
        } else {
            DocumentObjectModeV2::Normal
        };
        let member_name = if object.name.is_empty() {
            &object.id.0
        } else {
            &object.name
        };
        let authored_layer = original
            .layers
            .iter()
            .find(|l| l.id == props.authored_layer)
            .ok_or_else(|| invalid("native IFC block layer missing"))?;
        let material_source = if props.material.is_some() || authored_layer.material.is_some() {
            // A Parent binding can deliberately resolve to no material even
            // on a material-bearing member layer. Do not substitute that layer.
            DocumentMaterialSourceV2::Object
        } else {
            DocumentMaterialSourceV2::Layer
        };
        graph.objects.push(DocumentObjectV2 {
            id: object_id.clone(),
            name: format!("{} / {}", root.name, member_name),
            owner: DocumentOwnerV2::Model,
            mode,
            layer: props.authored_layer,
            material: props.material,
            material_source,
            geometry: DocumentGeometryV2::SessionEntity {
                id: entity_id.clone(),
            },
        });
        if let Some(row) = overrides.and_then(|a| a.get(&leaf.root_instance_id)) {
            // Storey association describes the whole occurrence and applies
            // to all its parts. A multi-member IFC class denotes the whole
            // product, not an independently inferred role for each member.
            if row.class.is_some() && root_leaf_counts[&leaf.root_instance_id] > 1 {
                return Err(unsupported(
                    "classified multi-member Block needs IFC aggregate semantics",
                ));
            }
            let mut assignment = row.clone();
            assignment.id = object_id.clone();
            assignments.push(assignment);
        }
        for source_id in leaf.instance_path.iter().chain([&leaf.object_id]) {
            projected
                .entry(source_id.clone())
                .or_default()
                .push(object_id.clone());
        }
        report.push(NativeBlockIfcProjection {
            root_instance: leaf.root_instance_id.0,
            instance_path: leaf.instance_path.into_iter().map(|p| p.0).collect(),
            source_object: leaf.object_id.0,
            source_body: leaf.entity_id.0,
            export_object: object_id.0,
            export_body: entity_id.0,
            geometry_to_world: m,
            instance_metre_transforms: leaf.instance_metre_transforms,
            geometry_to_definition: leaf.geometry_to_definition,
            max_world_placement_residual_m,
            volume_m3: expanded_volume,
        });
        entities.push(KernelEntityV2::Body { body: expanded });
    }
    let groups = graph
        .groups
        .iter()
        .map(|g| g.id.clone())
        .collect::<BTreeSet<_>>();
    for group in &mut graph.groups {
        let mut seen = BTreeSet::new();
        group.members = group
            .members
            .iter()
            .flat_map(|m| {
                if groups.contains(m) {
                    vec![m.clone()]
                } else {
                    projected.get(m).cloned().unwrap_or_default()
                }
            })
            .filter(|id| seen.insert(id.clone()))
            .collect();
    }
    let retained_objects = graph
        .objects
        .iter()
        .map(|o| o.id.clone())
        .collect::<BTreeSet<_>>();
    for material in &mut graph.materials {
        material
            .face_bindings
            .retain(|(id, _)| retained_objects.contains(id));
    }
    let mut session = KernelSessionV2::new("ifc-native-block-projection")
        .map_err(|_| invalid("create detached native IFC session"))?;
    session
        .execute(KernelCommandV2::ImportExchangeDocument { graph, entities })
        .map_err(|_| invalid("detached native IFC graph admission"))?;
    if !assignments.is_empty() {
        session
            .execute(KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Ifc(assignments),
            })
            .map_err(|_| {
                unsupported(
                    "detached IFC classification cannot be applied to locked objects or layers",
                )
            })?;
    }
    Ok((session, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::{
        primitives::create_box,
        session_document::{
            DocumentDefinitionV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentGroupV2,
            DocumentInstanceV2, DocumentLayerV2,
        },
    };

    fn id(n: u64) -> DocumentIdV2 {
        DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
    }

    fn fixture(angle: f64) -> KernelSessionV2 {
        let native_box = |name: &str, x: f64| KernelEntityV2::Body {
            body: create_box(
                BodyId(name.into()),
                RigidPlacement::try_from(Plane {
                    origin: Vec3::new(x, 0., 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                2.,
                3.,
                4.,
            )
            .unwrap(),
        };
        let loose = native_box("loose", 0.);
        let base = DocumentObjectV2 {
            id: id(2),
            name: "Existing wall".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: loose.id() },
        };
        let member = DocumentObjectV2 {
            id: id(3),
            name: "Native column".into(),
            owner: DocumentOwnerV2::Definition { id: id(4) },
            mode: DocumentObjectModeV2::DefinitionMember,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: native_box("linked-column", 1.9).into(),
            },
            ..base.clone()
        };
        let instance = |n, x| {
            let (s, c) = angle.sin_cos();
            let m = [
                [c, -s, 0., x],
                [s, c, 0., 0.23],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.],
            ];
            DocumentInstanceV2 {
                id: id(n),
                name: format!("Bay {n}"),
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
            layers: vec![DocumentLayerV2 {
                id: id(1),
                name: "Structural".into(),
                parent: None,
                material: None,
                color: [128, 128, 128, 0],
                plot_color: [0; 4],
                plot_weight_mm: 0.,
                visible: true,
                locked: false,
                expanded: true,
            }],
            materials: vec![],
            groups: vec![DocumentGroupV2 {
                id: id(7),
                name: "Floor".into(),
                members: vec![id(2), id(5), id(6)],
            }],
            definitions: vec![DocumentDefinitionV2 {
                id: id(4),
                name: "Repeated bay".into(),
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 4,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![id(3)],
            }],
            objects: vec![base, member],
            instances: vec![instance(5, 85.), instance(6, 87.)],
        };
        let mut session = KernelSessionV2::new("ifc-block-projection-fixture").unwrap();
        session
            .execute(KernelCommandV2::ImportExchangeDocument {
                graph,
                entities: vec![loose],
            })
            .unwrap();
        session
    }

    fn exercise(angle: f64, physical_ifc: bool) {
        let source = fixture(angle);
        let before = source.export_checkpoint_json().unwrap();
        let (detached, report) = project_native_blocks_for_ifc(&source).unwrap();
        assert_eq!(report.len(), 2);
        let graph = detached.document_graph().unwrap();
        assert!(graph.instances.is_empty() && graph.definitions.is_empty());
        assert_eq!(graph.objects.len(), 3);
        assert_eq!(graph.groups[0].members.len(), 3);
        assert_eq!(detached.entities().count(), 3);
        let mut export_ids = BTreeSet::new();
        let mut centers = Vec::new();
        for row in &report {
            assert!(export_ids.insert(row.export_body.clone()));
            assert_eq!(row.source_body, "linked-column");
            assert_eq!(row.source_object, id(3).0);
            assert_eq!(row.instance_path.len(), 1);
            assert_eq!(row.geometry_to_definition[0][3], 1.9);
            assert_eq!(row.instance_metre_transforms.len(), 1);
            assert!(row.max_world_placement_residual_m <= 1e-9);
            assert!((row.volume_m3 - 24.).abs() < 1e-10);
            let body = detached.body(&EntityIdV2(row.export_body.clone())).unwrap();
            let midpoint = measure(body).unwrap().centroid;
            let (s, c) = angle.sin_cos();
            let tx = row.instance_metre_transforms[0][0][3];
            let expected = Vec3::new(tx + 2.9 * c - 1.5 * s, 0.23 + 2.9 * s + 1.5 * c, 2.);
            assert!(midpoint.distance(expected) < 1e-9);
            centers.push(midpoint);
            assert_eq!(
                graph
                    .objects
                    .iter()
                    .find(|o| o.id.0 == row.export_object)
                    .unwrap()
                    .layer,
                id(1)
            );
        }
        assert!(centers[0].distance(centers[1]) > 1.9);
        let (other, again) = project_native_blocks_for_ifc(&source).unwrap();
        assert_eq!(
            report.iter().map(|r| &r.export_body).collect::<Vec<_>>(),
            again.iter().map(|r| &r.export_body).collect::<Vec<_>>()
        );
        assert_eq!(
            detached.export_checkpoint_json().unwrap(),
            other.export_checkpoint_json().unwrap()
        );
        if physical_ifc {
            let bytes = super::super::workbench::write_workbench_ifc(&detached).unwrap();
            let imported =
                super::super::read_ifc4_planar_exchange(std::str::from_utf8(&bytes).unwrap())
                    .unwrap();
            assert_eq!(imported.bodies.len(), 3);
            for source_center in centers {
                assert!(imported.bodies.iter().any(|b| {
                    let props = measure(b).unwrap();
                    (props.volume - 24.).abs() < 1e-9
                        && props.centroid.distance(source_center) < 1e-9
                }));
            }
        }
        assert_eq!(source.export_checkpoint_json().unwrap(), before);
        assert_eq!(source.document_graph().unwrap().instances.len(), 2);
    }

    #[test]
    fn decimal_block_occurrences_roundtrip_physical_ifc_without_touching_linked_source() {
        exercise(0., true);
    }

    #[test]
    fn proper_oblique_block_placement_preserves_local_shape_and_ordered_factors() {
        exercise(30_f64.to_radians(), false);
    }
}
