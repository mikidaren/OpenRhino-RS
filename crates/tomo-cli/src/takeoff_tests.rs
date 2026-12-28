use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    primitives::create_box,
    session_document::{
        DocumentDefinitionV2, DocumentGraphSchemaV2, DocumentInstanceV2, DocumentLayerV2,
        DocumentMaterialV2, DocumentObjectModeV2, DocumentObjectV2,
    },
    sweep_extrude::{create_heightfield_solid, create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};
use tomo_nurbs::{ControlPoint, NurbsSurface};

fn frame() -> RigidPlacement {
    Plane::xy().try_into().unwrap()
}

fn stock(id: &str) -> BrepBodyV2 {
    create_box(BodyId(id.into()), frame(), 4., 2., 3.).unwrap()
}

fn create_stock(s: &mut KernelSessionV2, id: &str) {
    s.execute(KernelCommandV2::Box {
        id: BodyId(id.into()),
        placement: frame(),
        width: 4.,
        depth: 2.,
        height: 3.,
    })
    .unwrap();
}

#[test]
fn wave_e3_takeoff_preserves_checkpoint_and_exact_known_box_quantities() {
    let mut s = KernelSessionV2::new("takeoff").unwrap();
    create_stock(&mut s, "box");
    let before = s.export_checkpoint_json().unwrap();
    let options = TakeoffOptions {
        require_complete: true,
        ..Default::default()
    };
    let r = takeoff_report(&s, &options).unwrap();
    let b = &r.rows[0];
    assert!(r.complete && b.issues.is_empty());
    assert_eq!(r.schema, "tomo.takeoff/1");
    assert_eq!(b.entity_id, "box");
    assert_eq!(b.volume_m3, Some(24.));
    assert_eq!(b.centroid_m, Some([2., 1., 1.5]));
    assert_eq!(b.surface_area_m2.value, Some(52.));
    assert_eq!(b.surface_area_m2.method, "analytic_numeric");
    assert_eq!(b.curtain_area_m2.method, "not_requested");
    let bounds = b.bounds_m.as_ref().unwrap();
    assert_eq!((bounds.min_lo, bounds.max_hi), ([0.; 3], [4., 2., 3.]));
    let g = &r.groups[0];
    assert_eq!((g.layer_id.as_ref(), g.material_id.as_ref()), (None, None));
    assert_eq!(
        (g.body_count, g.solid_count, g.measured_solid_count),
        (1, 1, 1)
    );
    assert_eq!(
        (g.volume_m3, g.surface_area_analytic_m2),
        (Some(24.), Some(52.))
    );
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let cold = KernelSessionV2::import_checkpoint_json("cold-takeoff", &before).unwrap();
    assert_eq!(
        serde_json::to_vec(&r).unwrap(),
        serde_json::to_vec(&takeoff_report(&cold, &options).unwrap()).unwrap()
    );
}

fn ring(p: &[[f64; 2]]) -> Vec<ProfileSegment> {
    p.iter()
        .copied()
        .zip(p.iter().copied().cycle().skip(1))
        .map(|(start, end)| ProfileSegment::Line { start, end })
        .collect()
}

#[test]
fn wave_e3_takeoff_spline_bounds_and_curtain_hole_are_not_mesh_or_flattened_areas() {
    // 4 by 3 by 2 sheeted solid with center quadratic control lifted 0.5 m.
    // Integral of each center Bernstein basis B_1^2 is 1/3. Volume is 24 + 2/3.
    let q = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        2. * f64::from(i),
                        1.5 * f64::from(j),
                        if (i, j) == (1, 1) { 2.5 } else { 2. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let surface = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, q).unwrap();
    let roof = create_heightfield_solid(
        BodyId("roof".into()),
        Plane::xy(),
        4.,
        3.,
        &surface,
        TOLERANCE,
    )
    .unwrap();
    let panel = create_planar_srf(
        BodyId("panel".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: ring(&[[0., 0.], [4., 0.], [4., 3.], [0., 3.]]),
            holes: vec![ring(&[[1., 1.], [1., 2.], [3., 2.], [3., 1.]])],
        },
        TOLERANCE,
    )
    .unwrap();
    let mut s = KernelSessionV2::new("spline-takeoff").unwrap();
    s.import_bodies_atomic_at(0, vec![roof, panel]).unwrap();
    let r = takeoff_report(
        &s,
        &TakeoffOptions {
            curtain_entity_ids: vec!["panel".into()],
            area_error_m2: 0.05,
            bounds_error_m: 0.005,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(r.complete, "{r:?}");
    let [panel, roof] = &r.rows[..] else {
        panic!("wrong report rows")
    };
    assert_eq!(panel.entity_id, "panel");
    assert!(!panel.is_solid);
    assert!(panel.volume_m3.is_none() && panel.centroid_m.is_none());
    assert_eq!(panel.curtain_area_m2.method, "certified_interval");
    assert!(
        panel.curtain_area_m2.lower.unwrap() <= 10. && panel.curtain_area_m2.upper.unwrap() >= 10.
    );
    assert_eq!(roof.entity_id, "roof");
    assert!((roof.volume_m3.unwrap() - 74. / 3.).abs() < 1e-9);
    assert_eq!(roof.surface_area_m2.method, "certified_interval");
    assert!(roof.surface_area_m2.value.is_none());
    let (lo, hi) = (
        roof.surface_area_m2.lower.unwrap(),
        roof.surface_area_m2.upper.unwrap(),
    );
    assert!(lo > 52. && hi - lo <= 0.05, "{lo} {hi}");
    let z = roof.bounds_m.as_ref().unwrap();
    assert!(z.max_lo[2] <= 2.125 && z.max_hi[2] >= 2.125);
    assert!(z.max_hi[2] - z.max_lo[2] <= 0.005);
}

fn uid(id: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{id:012x}"))
}

fn material(id: u32, name: &str) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: uid(id),
        name: name.into(),
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [0; 4],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
        reflectivity: 0.,
        shine: 0.,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.5,
        render_material_id: None,
        use_texture_alpha: false,
    }
}

#[test]
fn wave_e3_takeoff_uses_durable_material_layer_ids_and_never_counts_block_templates() {
    let a = KernelEntityV2::Body {
        body: stock("authored-a"),
    };
    let b = KernelEntityV2::Body {
        body: stock("authored-b"),
    };
    let layer = DocumentLayerV2 {
        id: uid(10),
        name: "same-name".into(),
        parent: None,
        material: Some(uid(20)),
        color: [0; 4],
        plot_color: [0; 4],
        plot_weight_mm: 0.5,
        visible: true,
        locked: false,
        expanded: true,
    };
    let layer_b = DocumentLayerV2 {
        id: uid(11),
        ..layer.clone()
    };
    let object =
        |id, item: &KernelEntityV2, target_layer, source, authored: Option<u32>| DocumentObjectV2 {
            id: uid(id),
            name: "panel".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(target_layer),
            material: authored.map(uid),
            material_source: source,
            geometry: DocumentGeometryV2::SessionEntity { id: item.id() },
        };
    let mut tr = [[0.; 4]; 4];
    for (i, row) in tr.iter_mut().enumerate() {
        row[i] = 1.;
    }
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer, layer_b],
        materials: vec![material(20, "same-material"), material(21, "same-material")],
        groups: vec![],
        definitions: vec![DocumentDefinitionV2 {
            id: uid(30),
            name: "stock definition".into(),
            description: "".into(),
            url: "".into(),
            url_tag: "".into(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: "".into(),
            members: vec![uid(60)],
        }],
        objects: vec![
            object(40, &a, 10, DocumentMaterialSourceV2::Layer, Some(21)),
            object(41, &b, 11, DocumentMaterialSourceV2::Object, Some(21)),
            DocumentObjectV2 {
                id: uid(60),
                name: "template".into(),
                owner: DocumentOwnerV2::Definition { id: uid(30) },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: uid(10),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity {
                    entity: KernelEntityV2::Body {
                        body: stock("template"),
                    }.into(),
                },
            },
        ],
        instances: vec![DocumentInstanceV2 {
            id: uid(70),
            name: "occurrence".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: uid(30),
            layer: uid(10),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform: tr,
            metre_transform: tr,
        }],
    };
    let mut s = KernelSessionV2::new("document-takeoff").unwrap();
    s.import_document_atomic_at(0, graph, vec![a, b]).unwrap();
    let r = takeoff_report(&s, &Default::default()).unwrap();
    assert!(!r.complete);
    assert_eq!(r.rows.len(), 2);
    assert_eq!(r.groups.len(), 2);
    assert!(r.groups.iter().all(|g| !g.complete));
    assert_eq!(r.groups[0].layer_name, r.groups[1].layer_name);
    assert_eq!(r.groups[0].material_name, r.groups[1].material_name);
    assert_eq!(r.groups[0].material_id.as_deref(), Some(uid(20).0.as_str()));
    assert_eq!(r.groups[1].material_id.as_deref(), Some(uid(21).0.as_str()));
    assert_eq!(
        r.groups.iter().map(|g| g.volume_m3.unwrap()).sum::<f64>(),
        48.
    );
    assert!(r
        .notes
        .iter()
        .any(|n| n.code == "unresolved_block_instance" && n.message.contains(&uid(70).0)));
    assert!(r
        .notes
        .iter()
        .any(|n| n.code == "definition_templates_not_counted"));
    assert!(takeoff_report(
        &s,
        &TakeoffOptions {
            require_complete: true,
            ..Default::default()
        }
    )
    .unwrap_err()
    .contains("incomplete"));
    let selected = takeoff_report(
        &s,
        &TakeoffOptions {
            entity_ids: vec!["authored-a".into()],
            require_complete: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(selected.complete);
    assert_eq!(selected.rows.len(), 1);
    assert!(s.entity(&EntityIdV2("template".into())).is_none());
}

#[test]
fn wave_e3_takeoff_never_infers_curtain_for_a_solid_and_strict_rejects() {
    let mut s = KernelSessionV2::new("strict-takeoff").unwrap();
    create_stock(&mut s, "box");
    let mut options = TakeoffOptions {
        curtain_entity_ids: vec!["box".into()],
        ..Default::default()
    };
    let r = takeoff_report(&s, &options).unwrap();
    assert!(!r.complete);
    assert_eq!(r.rows[0].volume_m3, Some(24.));
    assert_eq!(r.rows[0].curtain_area_m2.method, "unavailable");
    assert!(r.rows[0]
        .issues
        .iter()
        .any(|i| i.code == "curtain_area_unavailable"));
    options.require_complete = true;
    assert_eq!(
        takeoff_report(&s, &options).unwrap_err(),
        "takeoff is incomplete: box: Select an open curtain sheet, not a closed solid."
    );
    options.entity_ids = vec!["unknown".into()];
    assert!(takeoff_report(&s, &options).is_err());
}
