//! Native workbench IFC4 exchange; the strict authored source profile remains independent.
use super::*;
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2, session::KernelSessionV2, session_document::*,
};

// Stable namespace for generated IFC relationship/spatial IDs and absent native UUIDs.
// Actual native object/group UUIDs are reused, never regenerated on re-export.
pub(super) fn key(tag: &str, id: &str) -> String {
    let mut n = 0x6c62272e07bb014262b821756295c58du128;
    for b in tag.bytes().chain([0]).chain(id.bytes()) {
        n = (n ^ u128::from(b)).wrapping_mul(0x1000000000000000000013bu128);
    }
    let mut a = n.to_be_bytes();
    a[6] = (a[6] & 15) | 0x50;
    a[8] = (a[8] & 63) | 0x80;
    let h = a.iter().map(|v| format!("{v:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
fn fallback_name(name: &str, id: &str) -> String {
    if name.trim().is_empty() {
        id.to_owned()
    } else {
        name.to_owned()
    }
}
pub(super) fn cad_factor(unit: u32) -> Option<f64> {
    Some(match unit {
        1 => 1e-6,
        2 => 0.001,
        3 => 0.01,
        4 => 1.,
        5 => 1000.,
        8 => 0.0254,
        9 => 0.3048,
        _ => return None,
    })
}
fn invalid() -> Ifc4Error {
    Ifc4Error::Invalid("inconsistent IFC workbench document metadata")
}

/// Export the supplied native session (caller may first prepare a selected
/// subset). Geometry remains exact; an IFC project container is explicitly
/// generated for otherwise unclassified CAD solids, not guessed BIM roles.
pub fn write_workbench_ifc(session: &KernelSessionV2) -> R<Vec<u8>> {
    let graph = session.document_graph();
    if graph.is_some_and(|g| !g.instances.is_empty()) {
        return Err(Ifc4Error::Unsupported(
            "IFC workbench does not yet represent native block instances",
        ));
    }
    let project_id = "workbench-project".to_owned();
    let project = Ifc4Project {
        id: project_id.clone(),
        uuid: key("ifc-project", session.session_id()),
        name: "TOMO3D CAD model".into(),
    };
    let mut spatial = Vec::new();
    let mut parent = project_id;
    for (id, name, kind) in [
        ("workbench-site", "CAD Site", Ifc4SpatialKind::Site),
        (
            "workbench-building",
            "CAD Building",
            Ifc4SpatialKind::Building,
        ),
        ("workbench-storey", "CAD Model", Ifc4SpatialKind::Storey),
    ] {
        spatial.push(Ifc4Spatial {
            id: id.into(),
            uuid: key("ifc-spatial", id),
            name: name.into(),
            parent_id: parent,
            aggregation_uuid: key("ifc-aggregate", id),
            kind,
            world_frame: Plane::xy(),
        });
        parent = id.into();
    }
    let mut materials = BTreeMap::new();
    let mut occurrences = Vec::new();
    let mut bodies = Vec::new();
    let mut profiles = BTreeMap::new();
    let mut by_object = BTreeMap::new();
    let mut annotations = Vec::new();
    for (id, e) in session.entities() {
        let object = graph.and_then(|g| {
            g.objects.iter().find(
                |o| matches!(&o.geometry,DocumentGeometryV2::SessionEntity{id:oid} if oid==id),
            )
        });
        let uuid = object
            .map(|o| o.id.0.clone())
            .unwrap_or_else(|| key("ifc-body", &id.0));
        let name = object
            .map(|o| fallback_name(&o.name, &id.0))
            .unwrap_or_else(|| id.0.clone());
        let layer = if let (Some(g), Some(o)) = (graph, object) {
            let l = g
                .layers
                .iter()
                .find(|l| l.id == o.layer)
                .ok_or_else(invalid)?;
            Some(Ifc4Layer {
                id: format!("layer-{}", l.id.0),
                name: l.name.clone(),
                identifier: Some(l.id.0.clone()),
            })
        } else {
            Some(Ifc4Layer {
                id: "workbench-default-layer".into(),
                name: "Default".into(),
                identifier: None,
            })
        };
        let material = if let (Some(g), Some(o)) = (graph, object) {
            let props = session
                .document_effective_properties(&o.id, &[])
                .map_err(|_| invalid())?;
            if let Some(mid) = props.material {
                let m = g
                    .materials
                    .iter()
                    .find(|m| m.id == mid)
                    .ok_or_else(invalid)?;
                let material_id = format!("material-{}", m.id.0);
                materials
                    .entry(material_id.clone())
                    .or_insert_with(|| Ifc4Material {
                        id: material_id.clone(),
                        name: m.name.clone(),
                    });
                Some(Ifc4MaterialBinding {
                    material_id,
                    relation_uuid: key("ifc-material-relation", &uuid),
                })
            } else {
                None
            }
        } else {
            None
        };
        let geometry_id = BodyId(id.0.clone());
        if let Some(o) = object {
            by_object.insert(o.id.clone(), geometry_id.clone());
        }
        let occurrence = Ifc4Occurrence {
            predefined_type: None,
            object_type: None,
            body_id: geometry_id,
            uuid: uuid.clone(),
            name,
            storey_id: parent.clone(),
            containment_uuid: key("ifc-containment", &uuid),
            class: Ifc4ElementClass::BuildingElementProxy,
            layer,
            material,
            quantity: None,
        };
        match e {
            KernelEntityV2::Body { body } => {
                let profile = if geometry::sphere_radius(body).is_some()
                    || geometry::workbench_facets(body).is_ok()
                    || geometry::can_export(body, false).is_ok()
                {
                    Ifc4OccurrenceProfile::StrictDefault
                } else if geometry::can_export(body, true).is_ok() {
                    Ifc4OccurrenceProfile::CardinalFacets
                } else {
                    advanced::plan(body)?;
                    Ifc4OccurrenceProfile::AdvancedBrep
                };
                profiles.insert(body.id.clone(), profile);
                occurrences.push(occurrence);
                bodies.push(body);
            }
            KernelEntityV2::Curve { curve, .. } => annotations.push(WorkbenchAnnotation {
                occurrence,
                curve: curve.clone(),
            }),
            _ => {
                return Err(Ifc4Error::Unsupported(
                    "IFC workbench points need a geometric annotation representation",
                ))
            }
        }
    }
    let groups: Vec<_> = graph
        .into_iter()
        .flat_map(|g| &g.groups)
        .filter_map(|g| {
            let members = g
                .members
                .iter()
                .filter_map(|id| by_object.get(id).cloned())
                .collect::<Vec<_>>();
            (!members.is_empty()).then(|| WorkbenchGroup {
                uuid: g.id.0.clone(),
                name: g.name.clone(),
                relation_uuid: key("ifc-group-relation", &g.id.0),
                members,
            })
        })
        .collect();
    let model = Ifc4Model {
        assemblies: vec![],
        project,
        spatial,
        materials: materials.into_values().collect(),
        occurrences,
    };
    Ok(write_ifc4_profile(
        &model,
        &bodies,
        false,
        false,
        &[],
        &[],
        Some(&profiles),
        Some((
            &groups,
            graph.map(|g| g.unit_system).unwrap_or(4),
            &annotations,
        )),
    )?
    .text
    .into_bytes())
}
pub(super) fn make_layer(id: DocumentIdV2, name: String) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id,
        name,
        parent: None,
        material: None,
        color: [128, 128, 128, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn make_material(id: DocumentIdV2, name: String) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        id,
        name,
        face_bindings: vec![],
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [128, 128, 128, 0],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.,
        reflectivity: 0.,
        shine: 0.,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.,
        render_material_id: None,
        use_texture_alpha: false,
    }
}

/// Native solid products and standard CAD group/layer metadata become one
/// editable graph. IFC metres are normalized to native metres exactly once.
pub fn read_workbench_ifc(bytes: &[u8]) -> R<(DocumentGraphV2, Vec<KernelEntityV2>)> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| Ifc4Error::Invalid("IFC file is not SPF UTF-8"))?;
    let imported = import::read_workbench(text)?;
    let mut layers = BTreeMap::new();
    let mut materials = BTreeMap::new();
    let mut objects = Vec::new();
    let mut by_body = BTreeMap::new();
    for m in &imported.model.materials {
        materials.insert(
            m.id.clone(),
            make_material(
                DocumentIdV2(key("ifc-import-material", &m.id)),
                m.name.clone(),
            ),
        );
    }
    for o in imported.model.occurrences.into_iter().chain(
        imported
            .workbench_annotations
            .iter()
            .map(|a| a.occurrence.clone()),
    ) {
        let (layer_key, name, uuid) = if let Some(l) = o.layer {
            let uuid = l
                .identifier
                .as_deref()
                .filter(|id| uuid_number(id).is_ok())
                .map(str::to_owned)
                .unwrap_or_else(|| key("ifc-import-layer", &l.id));
            (l.id, l.name, uuid)
        } else {
            (
                "workbench-default-layer".into(),
                "Default".into(),
                key("ifc-import-layer", "Default"),
            )
        };
        let layer = layers
            .entry(layer_key)
            .or_insert_with(|| make_layer(DocumentIdV2(uuid), name))
            .id
            .clone();
        let material = o
            .material
            .map(|m| {
                materials
                    .get(&m.material_id)
                    .map(|m| m.id.clone())
                    .ok_or_else(invalid)
            })
            .transpose()?;
        let oid = DocumentIdV2(o.uuid);
        by_body.insert(o.body_id.clone(), oid.clone());
        objects.push(DocumentObjectV2 {
            id: oid,
            name: o.name,
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer,
            material,
            material_source: DocumentMaterialSourceV2::Object,
            geometry: DocumentGeometryV2::SessionEntity {
                id: tomo_nurbs::brep::v2::command::EntityIdV2(o.body_id.0),
            },
        });
    }
    let groups = imported
        .workbench_groups
        .into_iter()
        .map(|g| {
            let members = g
                .members
                .iter()
                .map(|b| by_body.get(b).cloned().ok_or_else(invalid))
                .collect::<R<Vec<_>>>()?;
            Ok(DocumentGroupV2 {
                id: DocumentIdV2(g.uuid),
                name: g.name,
                members,
            })
        })
        .collect::<R<Vec<_>>>()?;
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: imported.cad_unit_system,
        metres_per_unit: cad_factor(imported.cad_unit_system).unwrap_or(1.),
        source_omissions: vec![],
        layers: layers.into_values().collect(),
        materials: materials.into_values().collect(),
        groups,
        definitions: vec![],
        objects,
        instances: vec![],
    };
    let entities = imported
        .bodies
        .into_iter()
        .map(|body| KernelEntityV2::Body { body })
        .chain(
            imported
                .workbench_annotations
                .into_iter()
                .map(|a| KernelEntityV2::Curve {
                    id: tomo_nurbs::brep::v2::command::EntityIdV2(a.occurrence.body_id.0),
                    curve: a.curve,
                }),
        )
        .collect();
    Ok((graph, entities))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        command::EntityIdV2,
        measure::measure,
        primitives::{create_box, create_cylinder, create_sphere},
    };
    fn uid(n: u64) -> DocumentIdV2 {
        DocumentIdV2(format!("91d00000-1234-4000-8000-{n:012x}"))
    }
    fn layer(n: u64, name: &str) -> DocumentLayerV2 {
        DocumentLayerV2 {
            id: uid(n),
            name: name.into(),
            parent: None,
            material: None,
            color: [128, 128, 128, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }
    }
    fn object(n: u64, name: &str, l: u64, id: &str) -> DocumentObjectV2 {
        DocumentObjectV2 {
            id: uid(n),
            name: name.into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(l),
            material: None,
            material_source: DocumentMaterialSourceV2::Object,
            geometry: DocumentGeometryV2::SessionEntity {
                id: EntityIdV2(id.into()),
            },
        }
    }
    #[test]
    fn workbench_native_closed_curve_and_arc_remain_analytic() {
        use tomo_nurbs::brep::v2::{Curve3D, ParameterRange};
        let frame = Plane::xy();
        let curves = vec![
            Curve3D::Circle { frame, radius: 2. },
            Curve3D::NurbsCurve {
                curve: tomo_nurbs::nurbs_ellipse(frame, 3., 1.).unwrap(),
            },
            Curve3D::Arc {
                frame,
                radius: 2.,
                angles: ParameterRange { min: 0.1, max: 1.5 },
            },
        ];
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            layers: vec![layer(1, "Curves")],
            materials: vec![],
            groups: vec![],
            definitions: vec![],
            objects: (0..3)
                .map(|i| object(10 + i, &format!("curve{i}"), 1, &format!("curve{i}")))
                .collect(),
            instances: vec![],
        };
        let mut session = KernelSessionV2::new("ifc-conic").unwrap();
        let entities = curves
            .iter()
            .enumerate()
            .map(|(i, curve)| KernelEntityV2::Curve {
                id: EntityIdV2(format!("curve{i}")),
                curve: curve.clone(),
            })
            .collect();
        session
            .import_document_atomic_at(0, graph, entities)
            .unwrap();
        let bytes = write_workbench_ifc(&session).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("IFCTRIMMEDCURVE("));
        assert!(text.contains("IFCRATIONALBSPLINECURVEWITHKNOTS("));
        let (g, entities) = read_workbench_ifc(&bytes).unwrap();
        assert_eq!(g.objects.len(), 3);
        for c in &curves {
            assert!(entities
                .iter()
                .any(|e| matches!(e,KernelEntityV2::Curve{curve,..}if curve==c)));
        }
    }
    #[test]
    fn workbench_mixed_standalone_spline_line_and_group() {
        use tomo_nurbs::brep::v2::Curve3D;
        use tomo_nurbs::{ControlPoint, NurbsCurve};
        let spline = NurbsCurve::new(
            2,
            vec![0., 0., 0., 0.5, 1., 1., 1.],
            vec![
                ControlPoint::new(Vec3::new(0., 0., 2.), 1.),
                ControlPoint::new(Vec3::new(1., 2., 1.), 0.8),
                ControlPoint::new(Vec3::new(3., 2., 3.), 1.2),
                ControlPoint::new(Vec3::new(4., 0., 4.), 1.),
            ],
            false,
        )
        .unwrap();
        let line = Curve3D::Line {
            start: Vec3::new(0., 0., 0.),
            end: Vec3::new(2., 3., 4.),
        };
        use tomo_nurbs::brep::v2::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let ring = |p: &[[f64; 2]]| {
            p.iter()
                .copied()
                .zip(p.iter().copied().cycle().skip(1))
                .map(|(start, end)| ProfileSegment::Line { start, end })
                .collect()
        };
        let b = create_extrude_profile(
            BodyId("solid".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: ring(&[[0., 0.], [4., 0.], [4., 3.], [0., 3.]]),
                holes: vec![ring(&[[1., 1.], [1., 2.], [3., 2.], [3., 1.]])],
            },
            Vec3::new(0., 0., 0.25),
            1e-9,
        )
        .unwrap();
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 9,
            metres_per_unit: 0.3048,
            source_omissions: vec![],
            layers: vec![layer(1, "Building"), layer(2, "Reference")],
            materials: vec![],
            groups: vec![DocumentGroupV2 {
                id: uid(3),
                name: "Building curves".into(),
                members: vec![uid(4), uid(5), uid(6)],
            }],
            definitions: vec![],
            objects: vec![
                object(4, "Solid", 1, "solid"),
                object(5, "Path", 2, "spline"),
                object(6, "Axis", 2, "line"),
            ],
            instances: vec![],
        };
        let mut session = KernelSessionV2::new("ifc-mixed").unwrap();
        session
            .import_document_atomic_at(
                0,
                graph,
                vec![
                    KernelEntityV2::Body { body: b },
                    KernelEntityV2::Curve {
                        id: EntityIdV2("spline".into()),
                        curve: Curve3D::NurbsCurve {
                            curve: spline.clone(),
                        },
                    },
                    KernelEntityV2::Curve {
                        id: EntityIdV2("line".into()),
                        curve: line.clone(),
                    },
                ],
            )
            .unwrap();
        let bytes = write_workbench_ifc(&session).unwrap();
        if let Some(folder) = std::env::var_os("TOMO_B3_IFC_PROOF_DIR") {
            std::fs::write(
                std::path::PathBuf::from(folder).join("building-window-curves.ifc"),
                &bytes,
            )
            .unwrap();
        }

        let text = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(text.matches("=IFCANNOTATION(").count(), 2);
        assert!(text.contains("=IFCRATIONALBSPLINECURVEWITHKNOTS("));
        assert!(text.contains("=IFCPOLYLINE("));
        let (graph, entities) = read_workbench_ifc(&bytes).unwrap();
        assert_eq!(graph.unit_system, 9);
        assert_eq!(graph.groups[0].members.len(), 3);
        assert_eq!(entities.len(), 3);
        assert!(entities.iter().any(|e|matches!(e,KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..}if curve==&spline)));
        assert!(entities
            .iter()
            .any(|e| matches!(e,KernelEntityV2::Curve{curve,..}if curve==&line)));
        let mut cold = KernelSessionV2::new("ifc-mixed-cold").unwrap();
        cold.import_document_atomic_at(0, graph, entities).unwrap();
        assert_eq!(cold.entities().count(), 3);
    }
    #[test]
    fn workbench_window_void_native_inner_boundaries_survive() {
        use tomo_nurbs::brep::v2::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let ring = |p: &[[f64; 2]]| {
            p.iter()
                .copied()
                .zip(p.iter().copied().cycle().skip(1))
                .map(|(start, end)| ProfileSegment::Line { start, end })
                .collect()
        };
        let body = create_extrude_profile(
            BodyId("window-wall".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: ring(&[[0., 0.], [4., 0.], [4., 3.], [0., 3.]]),
                holes: vec![ring(&[[1., 1.], [1., 2.], [3., 2.], [3., 1.]])],
            },
            Vec3::new(0., 0., 0.25),
            1e-9,
        )
        .unwrap();
        let mut session = KernelSessionV2::new("window-wall").unwrap();
        let m = measure(&body).unwrap();
        session.import_bodies_atomic_at(0, vec![body]).unwrap();
        let bytes = write_workbench_ifc(&session).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("IFCFACEBOUND("));
        let (_, entities) = read_workbench_ifc(&bytes).unwrap();
        let KernelEntityV2::Body { body } = &entities[0] else {
            panic!("expected wall")
        };
        let cold = measure(body).unwrap();
        assert!((m.volume - cold.volume).abs() < 1e-9);
        assert!((m.area - cold.area).abs() < 1e-9);
        assert_eq!(
            body.faces
                .iter()
                .map(|f| f.inner_loops.len())
                .sum::<usize>(),
            2
        );
    }
    #[test]
    fn workbench_native_doorway_reopen_preserves_actual_nonconvex_solid() {
        let source = include_bytes!("fixtures/g4-native-cardinal-doorway.ifc");
        let (graph, entities) = read_workbench_ifc(source).unwrap();
        let mut session = KernelSessionV2::new("ifc-doorway").unwrap();
        session
            .import_document_atomic_at(0, graph, entities)
            .unwrap();
        let original = session.entities().next().unwrap().1;
        let KernelEntityV2::Body { body } = original else {
            panic!("expected body")
        };
        let expected = measure(body).unwrap();
        let bytes = write_workbench_ifc(&session).unwrap();
        let (graph, entities) = read_workbench_ifc(&bytes).unwrap();
        assert_eq!(graph.objects.len(), 1);
        let KernelEntityV2::Body { body } = &entities[0] else {
            panic!("expected body")
        };
        let m = measure(body).unwrap();
        assert!((m.volume - expected.volume).abs() < 1e-9);
        assert!((m.area - expected.area).abs() < 1e-9);
    }
    #[test]
    fn workbench_analytic_sphere_no_facets() {
        let mut session = KernelSessionV2::new("ifc-sphere").unwrap();
        let body = create_sphere(
            BodyId("sphere".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.,
        )
        .unwrap();
        session.import_bodies_atomic_at(0, vec![body]).unwrap();
        let bytes = write_workbench_ifc(&session).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("IFCSPHERE("));
        assert!(!text.contains("IFCFACETEDBREP("));
        let (_, entities) = read_workbench_ifc(&bytes).unwrap();
        let KernelEntityV2::Body { body } = &entities[0] else {
            panic!("expected sphere")
        };
        assert!((measure(body).unwrap().volume - 32. * std::f64::consts::PI / 3.).abs() < 1e-9);
    }
    #[test]
    fn workbench_multi_body_rotated_cylinder_groups_names_units_and_cold_reopen() {
        let origin = Vec3::new(0.15, 0.23, 0.);
        let theta = std::f64::consts::PI / 6.;
        let x = Vec3::new(theta.cos(), theta.sin(), 0.);
        let z = Vec3::new(0., 0., 1.);
        let pose = RigidPlacement::try_from(Plane {
            origin,
            x_axis: x,
            y_axis: z.cross(x),
            normal: z,
        })
        .unwrap();
        let box_body = create_box(BodyId("wall".into()), pose, 2., 3., 4.).unwrap();
        let cylinder = create_cylinder(
            BodyId("pillar".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            1.,
            3.,
        )
        .unwrap();
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 2,
            metres_per_unit: 0.001,
            source_omissions: vec![],
            layers: vec![layer(1, "墙体"), layer(2, "Columns")],
            materials: vec![],
            groups: vec![DocumentGroupV2 {
                id: uid(3),
                name: "楼层".into(),
                members: vec![uid(4), uid(5)],
            }],
            definitions: vec![],
            objects: vec![
                object(4, "墙体 α", 1, "wall"),
                object(5, "圆柱", 2, "pillar"),
            ],
            instances: vec![],
        };
        let mut session = KernelSessionV2::new("ifc-original").unwrap();
        session
            .import_document_atomic_at(
                0,
                graph,
                vec![
                    KernelEntityV2::Body { body: box_body },
                    KernelEntityV2::Body { body: cylinder },
                ],
            )
            .unwrap();
        let bytes = write_workbench_ifc(&session).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("IFCGROUP("));
        assert!(text.contains("IFCRELASSIGNSTOGROUP("));
        assert!(text.contains("IFCEXTRUDEDAREASOLID("));
        let (graph, entities) = read_workbench_ifc(&bytes).unwrap();
        assert_eq!(graph.objects.len(), 2);
        assert_eq!(graph.unit_system, 2);
        assert_eq!(graph.metres_per_unit, 0.001);
        assert_eq!(graph.groups.len(), 1);
        assert_eq!(graph.groups[0].name, "楼层");
        assert_eq!(graph.groups[0].members.len(), 2);
        assert!(graph.layers.iter().any(|l| l.name == "墙体"));
        assert!(graph
            .objects
            .iter()
            .any(|o| o.id == uid(4) && o.name == "墙体 α"));
        let mut cold = KernelSessionV2::new("ifc-cold").unwrap();
        cold.import_document_atomic_at(0, graph, entities).unwrap();
        let values: Vec<_> = cold
            .entities()
            .filter_map(|(_, e)| {
                if let KernelEntityV2::Body { body } = e {
                    Some(measure(body).unwrap().volume)
                } else {
                    None
                }
            })
            .collect();
        assert!(values.iter().any(|v| (*v - 24.).abs() < 1e-9));
        assert!(values
            .iter()
            .any(|v| (*v - 3. * std::f64::consts::PI).abs() < 1e-9));
        assert_eq!(cold.history_depths().0, 1);
    }
}
