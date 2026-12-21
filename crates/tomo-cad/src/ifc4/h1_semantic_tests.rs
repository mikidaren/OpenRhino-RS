use super::*;
use tomo_nurbs::brep::v2::primitives::create_box;

fn u(n: u64) -> String {
    format!("00112233-4455-6677-8899-{n:012x}")
}
fn model(p: Plane) -> Ifc4Model {
    Ifc4Model {
        project: Ifc4Project {
            id: "project".into(),
            uuid: u(1),
            name: "Project".into(),
        },
        spatial: vec![
            Ifc4Spatial {
                id: "site".into(),
                uuid: u(2),
                name: "Site".into(),
                parent_id: "project".into(),
                aggregation_uuid: u(3),
                kind: Ifc4SpatialKind::Site,
                world_frame: p,
            },
            Ifc4Spatial {
                id: "building".into(),
                uuid: u(4),
                name: "Building".into(),
                parent_id: "site".into(),
                aggregation_uuid: u(5),
                kind: Ifc4SpatialKind::Building,
                world_frame: p,
            },
            Ifc4Spatial {
                id: "storey".into(),
                uuid: u(6),
                name: "Storey".into(),
                parent_id: "building".into(),
                aggregation_uuid: u(7),
                kind: Ifc4SpatialKind::Storey,
                world_frame: p,
            },
        ],
        materials: vec![Ifc4Material {
            id: "brick".into(),
            name: "Explicit material".into(),
        }],
        occurrences: vec![Ifc4Occurrence {
            body_id: BodyId("panel".into()),
            uuid: u(8),
            name: "墙 O'Neil \\ 😀 #1;".into(),
            storey_id: "storey".into(),
            containment_uuid: u(9),
            class: Ifc4ElementClass::Wall,
            layer: None,
            material: Some(Ifc4MaterialBinding {
                material_id: "brick".into(),
                relation_uuid: u(10),
            }),
            quantity: Some(Ifc4QuantityRequest {
                set_uuid: u(11),
                relation_uuid: u(12),
                volume: true,
                surface_area: true,
            }),
        }],
    }
}
fn pose(d: f64) -> Plane {
    Plane {
        origin: Vec3::new(d, -d, d),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_z(),
        normal: -Vec3::unit_x(),
    }
}
fn body(p: Plane) -> BrepBodyV2 {
    let child = Plane {
        origin: p.origin + p.x_axis * (5. / 1024.),
        ..p
    };
    create_box(
        BodyId("panel".into()),
        RigidPlacement::try_from(child).unwrap(),
        2.,
        1.,
        5. / 1024.,
    )
    .unwrap()
}

#[test]
fn h1_semantic_classes_cold_source_read_and_strict_extra_refusal() {
    let p = pose(1e7);
    let b = body(p);
    for class in [
        Ifc4ElementClass::Column,
        Ifc4ElementClass::Beam,
        Ifc4ElementClass::CurtainWall,
        Ifc4ElementClass::Door,
        Ifc4ElementClass::Window,
    ] {
        let mut m = model(p);
        m.occurrences[0].class = class;
        m.occurrences[0].layer = Some(Ifc4Layer {
            id: "l".into(),
            name: "图层".into(),
            identifier: None,
        });
        let f = write_ifc4(&m, &[&b]).unwrap();
        let r = read_ifc4(&f.text).unwrap();
        assert_eq!(r.bodies.len(), 1);
        assert_eq!(r.model.occurrences[0].class, class);
        assert_eq!(r.model.occurrences[0].uuid, m.occurrences[0].uuid);
        assert_eq!(r.model.occurrences[0].layer.as_ref().unwrap().name, "图层");
        assert_eq!(r.bodies[0].placement, b.placement);
        assert!(r.openings.is_empty());
        let extra = f.text.replace(
            "ENDSEC;\nEND-ISO",
            "#199999=IFCMATERIAL('unbound',$,$);\nENDSEC;\nEND-ISO",
        );
        assert!(read_ifc4(&extra).is_err());
    }
}

fn prism(id: &str, [x0, y0, z0]: [f64; 3], [x1, y1, z1]: [f64; 3]) -> BrepBodyV2 {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., z0),
                ..Plane::xy()
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., z1 - z0),
        1e-9,
    )
    .unwrap()
}
#[test]
fn h1_explicit_gross_host_void_cuts_native_material() {
    let host = prism("panel", [0., 0., 0.], [8., 1., 4.]);
    let mut tool = prism("void", [0., 0., 0.], [3., 4., 3.]);
    tool.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(2., -1., 0.),
        ..Plane::xy()
    })
    .unwrap();
    let m = model(Plane::xy());
    // Explicit material quantities are net after true Boolean deduction.
    let spec = Ifc4Opening {
        predefined_type: Ifc4OpeningType::Opening,
        host_body_id: host.id.clone(),
        uuid: u(20),
        name: "Authored void".into(),
        relation_uuid: u(21),
        body: &tool,
    };
    let f = write_ifc4_with_openings(&m, &[&host], &[spec]).unwrap();
    assert!(f.text.contains("IFCOPENINGELEMENT(") && f.text.contains("IFCRELVOIDSELEMENT("));
    let r = read_ifc4(&f.text).unwrap();
    assert_eq!(r.bodies.len(), 1);
    assert_eq!(r.openings.len(), 1);
    let o = &r.openings[0];
    assert_eq!(
        (o.gross_volume_m3, o.removed_volume_m3, o.net_volume_m3),
        (32., 9., 23.)
    );
    assert_eq!(measure(&r.bodies[0]).unwrap().volume, 23.);
    assert_eq!(f.occurrences[0].volume_m3, Some(23.));
    assert_eq!(o.host_body_id, r.bodies[0].id);
    let replay = Ifc4Opening {
        host_body_id: o.host_body_id.clone(),
        predefined_type: o.predefined_type,
        uuid: o.opening_uuid.clone(),
        name: o.name.clone(),
        relation_uuid: o.relation_uuid.clone(),
        body: &o.opening_body,
    };
    let replay_file = write_ifc4_with_openings(&r.model, &[&o.gross_body], &[replay]).unwrap();
    let cold = read_ifc4(&replay_file.text).unwrap();
    assert_eq!(cold.model.occurrences[0].uuid, r.model.occurrences[0].uuid);
    assert_eq!(
        measure(&cold.bodies[0]).unwrap(),
        measure(&r.bodies[0]).unwrap()
    );
    assert_eq!(cold.openings[0].opening_uuid, o.opening_uuid);
    if let Ok(path) = std::env::var("TOMO_H1_OPENING_WITNESS") {
        std::fs::write(path, &f.text).unwrap();
    }

    assert!(read_ifc4(&f.text.replace("IFCRELVOIDSELEMENT", "IFCRELFILLSELEMENT")).is_err());
    let no_cut = prism("void", [20., -1., 0.], [23., 3., 3.]);
    let spec = Ifc4Opening {
        predefined_type: Ifc4OpeningType::Opening,
        host_body_id: host.id.clone(),
        uuid: u(20),
        name: "Wrong void".into(),
        relation_uuid: u(21),
        body: &no_cut,
    };
    assert!(write_ifc4_with_openings(&m, &[&host], &[spec]).is_err());
}

#[test]
fn h1_optional_independent_author_fixture() {
    if let Ok(p) = std::env::var("TOMO_H1_SEMANTIC_EXTERNAL") {
        let text = std::fs::read_to_string(p).unwrap();
        let r = read_ifc4(&text).unwrap();
        eprintln!(
            "native source bodies={}, openings={}",
            r.bodies.len(),
            r.openings.len()
        );
        for q in &r.quantities {
            eprintln!("quantity evidence {:?}", q);
        }
        for o in r.openings {
            eprintln!(
                "net {} gross {} removed {}",
                o.net_volume_m3, o.gross_volume_m3, o.removed_volume_m3
            );
        }
    }
}

#[test]
fn h1_decimal_quantity_admission_uses_only_explicit_rounding() {
    let p = Plane::xy();
    let mut m = model(p);
    m.occurrences[0].class = Ifc4ElementClass::Roof;
    let b = tomo_nurbs::brep::v2::primitives::create_cylinder(
        BodyId("panel".into()),
        RigidPlacement::try_from(p).unwrap(),
        1.,
        2.,
    )
    .unwrap();
    let f = write_ifc4(&m, &[&b]).unwrap();
    let original = read_ifc4(&f.text).unwrap();
    assert_eq!(original.quantities[0].method, "exact_binary64");
    let q = original.quantities[0].native_volume_m3.unwrap();
    let source = real(q).unwrap();
    let rounded = format!("{q:.14e}").replace('e', "E");
    let rounded_file = f.text.replace(
        &format!("'MaterialVolume',$,$,{source},$"),
        &format!("'MaterialVolume',$,$,{rounded},$"),
    );
    assert_ne!(f.text, rounded_file);
    let read = read_ifc4(&rounded_file).unwrap();
    assert_eq!(
        read.quantities[0].method,
        "canonical_15_significant_decimal"
    );
    assert_eq!(read.quantities[0].native_volume_m3, Some(q));
    assert_ne!(read.quantities[0].source_volume_m3, Some(q));
    let wrong = rounded_file.replace(
        &format!("'MaterialVolume',$,$,{rounded},$"),
        "'MaterialVolume',$,$,6.28,$",
    );
    assert!(read_ifc4(&wrong).is_err());
}
