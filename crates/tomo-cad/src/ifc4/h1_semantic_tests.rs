use super::*;
use tomo_nurbs::brep::v2::primitives::create_box;

fn u(n: u64) -> String {
    format!("00112233-4455-6677-8899-{n:012x}")
}
fn model(p: Plane) -> Ifc4Model {
    Ifc4Model {
        assemblies: vec![],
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
            predefined_type: None,
            object_type: None,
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
        Ifc4ElementClass::Footing,
        Ifc4ElementClass::Stair,
        Ifc4ElementClass::StairFlight,
        Ifc4ElementClass::Railing,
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

#[test]
fn cad2bim_native_semantics_all_classes_and_fill() {
    let mut m = model(Plane::xy());
    m.materials.clear();
    m.occurrences.clear();
    let classes = [
        Ifc4ElementClass::Wall,
        Ifc4ElementClass::Door,
        Ifc4ElementClass::Beam,
        Ifc4ElementClass::Slab,
        Ifc4ElementClass::Footing,
        Ifc4ElementClass::Roof,
        Ifc4ElementClass::Column,
        Ifc4ElementClass::Window,
        Ifc4ElementClass::CurtainWall,
        Ifc4ElementClass::Stair,
        Ifc4ElementClass::StairFlight,
        Ifc4ElementClass::Railing,
    ];
    let mut bodies = vec![
        prism("wall", [0., 0., 0.], [8., 1., 4.]),
        prism("door", [2., 0.25, 0.], [5., 0.75, 3.]),
    ];
    for i in 2..classes.len() {
        let x = 10. + i as f64 * 4.;
        bodies.push(prism(&format!("part-{i}"), [x, 0., 0.], [x + 2., 1., 1.]));
    }
    let mut upper = m.spatial.last().unwrap().clone();
    upper.id = "upper".into();
    upper.name = "Upper floor".into();
    upper.uuid = u(100);
    upper.aggregation_uuid = u(101);
    upper.world_frame.origin.z = 4.;
    m.spatial.push(upper);
    for (i, (class, body)) in classes.iter().zip(&mut bodies).enumerate() {
        if i >= 8 {
            let mut frame = body.placement.frame();
            frame.origin.z += 4.;
            body.placement = RigidPlacement::try_from(frame).unwrap();
        }
        m.occurrences.push(Ifc4Occurrence {
            predefined_type: None,
            object_type: None,
            body_id: body.id.clone(),
            uuid: u(200 + i as u64),
            name: format!("Part {i}"),
            storey_id: if i >= 8 { "upper" } else { "storey" }.into(),
            containment_uuid: u(300 + i as u64),
            class: *class,
            layer: None,
            material: None,
            quantity: None,
        });
    }
    let tool = prism("opening", [2., -1., 0.], [5., 3., 3.]);
    let opening = Ifc4Opening {
        host_body_id: bodies[0].id.clone(),
        predefined_type: Ifc4OpeningType::Opening,
        uuid: u(400),
        name: "Door opening".into(),
        relation_uuid: u(401),
        body: &tool,
    };
    let filling = Ifc4Filling {
        opening_uuid: u(400),
        filling_body_id: bodies[1].id.clone(),
        relation_uuid: u(402),
    };
    let profiles = bodies
        .iter()
        .map(|b| Ifc4ProfileBinding {
            body_id: b.id.clone(),
            profile: Ifc4OccurrenceProfile::StrictDefault,
        })
        .collect::<Vec<_>>();
    let refs = bodies.iter().collect::<Vec<_>>();
    let out = write_ifc4_mixed_with_fills(&m, &refs, &profiles, &[opening], &[filling]).unwrap();
    let cold = read_ifc4(&out.text).unwrap();
    assert_eq!(cold.bodies.len(), classes.len());
    assert_eq!(
        cold.model
            .spatial
            .iter()
            .filter(|p| p.kind == Ifc4SpatialKind::Storey)
            .count(),
        2
    );
    for original in &m.occurrences {
        let decoded = cold
            .model
            .occurrences
            .iter()
            .find(|p| p.uuid == original.uuid)
            .unwrap();
        assert_eq!(decoded.class, original.class);
        let level = cold
            .model
            .spatial
            .iter()
            .find(|s| s.id == decoded.storey_id)
            .unwrap();
        assert_eq!(
            level.world_frame.origin.z,
            if original.storey_id == "upper" {
                4.
            } else {
                0.
            }
        );
    }
    let o = &cold.openings[0];
    assert_eq!(
        (o.gross_volume_m3, o.removed_volume_m3, o.net_volume_m3),
        (32., 9., 23.)
    );
    let fill = o.filling.as_ref().unwrap();
    let door = cold
        .model
        .occurrences
        .iter()
        .find(|p| p.class == Ifc4ElementClass::Door)
        .unwrap();
    assert_eq!(fill.filling_body_id, door.body_id);
    assert_eq!(fill.relation_uuid, u(402));
    if let Ok(path) = std::env::var("TOMO_CAD2BIM_IFC_WITNESS") {
        std::fs::write(path, &out.text).unwrap();
    }
}

#[test]
fn cad2bim_three_real_openings_and_fills_on_one_wall() {
    let mut m = model(Plane::xy());
    m.materials.clear();
    m.occurrences.clear();
    let bodies = [
        prism("wall", [0., 0., 0.], [12., 1., 4.]),
        prism("door", [1., 0.25, 0.], [3., 0.75, 3.]),
        prism("window1", [5., 0.25, 1.], [7., 0.75, 2.5]),
        prism("window2", [9., 0.25, 1.], [11., 0.75, 2.5]),
    ];
    let tools = [
        prism("door-hole", [1., -1., 0.], [3., 3., 3.]),
        prism("window-hole1", [5., -1., 1.], [7., 3., 2.5]),
        prism("window-hole2", [9., -1., 1.], [11., 3., 2.5]),
    ];
    for (k, b) in bodies.iter().enumerate() {
        m.occurrences.push(Ifc4Occurrence {
            predefined_type: None,
            object_type: None,
            body_id: b.id.clone(),
            uuid: u(500 + k as u64),
            name: b.id.0.clone(),
            storey_id: "storey".into(),
            containment_uuid: u(510 + k as u64),
            class: if k == 0 {
                Ifc4ElementClass::Wall
            } else if k == 1 {
                Ifc4ElementClass::Door
            } else {
                Ifc4ElementClass::Window
            },
            layer: None,
            material: None,
            quantity: if k == 0 {
                Some(Ifc4QuantityRequest {
                    set_uuid: u(520),
                    relation_uuid: u(521),
                    volume: true,
                    surface_area: false,
                })
            } else {
                None
            },
        });
    }
    let profiles = bodies
        .iter()
        .map(|b| Ifc4ProfileBinding {
            body_id: b.id.clone(),
            profile: Ifc4OccurrenceProfile::StrictDefault,
        })
        .collect::<Vec<_>>();
    let openings = tools
        .iter()
        .enumerate()
        .map(|(k, b)| Ifc4Opening {
            host_body_id: bodies[0].id.clone(),
            predefined_type: Ifc4OpeningType::Opening,
            uuid: u(530 + k as u64),
            name: b.id.0.clone(),
            relation_uuid: u(540 + k as u64),
            body: b,
        })
        .collect::<Vec<_>>();
    let fillings = bodies[1..]
        .iter()
        .enumerate()
        .map(|(k, b)| Ifc4Filling {
            opening_uuid: u(530 + k as u64),
            filling_body_id: b.id.clone(),
            relation_uuid: u(550 + k as u64),
        })
        .collect::<Vec<_>>();
    let out = write_ifc4_mixed_with_fills(
        &m,
        &bodies.iter().collect::<Vec<_>>(),
        &profiles,
        &openings,
        &fillings,
    )
    .unwrap();
    let parsed = read_ifc4(&out.text).unwrap();
    assert_eq!(parsed.bodies.len(), 4);
    assert_eq!(parsed.openings.len(), 3);
    let wall = parsed
        .model
        .occurrences
        .iter()
        .find(|o| o.class == Ifc4ElementClass::Wall)
        .unwrap();
    let net = parsed.bodies.iter().find(|b| b.id == wall.body_id).unwrap();
    assert_eq!(measure(net).unwrap().volume, 36.);
    let mut removed = parsed
        .openings
        .iter()
        .map(|o| {
            assert_eq!(o.gross_volume_m3, 48.);
            assert_eq!(o.combined_host_net_volume_m3, Some(36.));
            assert!(o.filling.is_some());
            o.removed_volume_m3
        })
        .collect::<Vec<_>>();
    removed.sort_by(f64::total_cmp);
    assert_eq!(removed, vec![3., 3., 6.]);
    let bundle = prepare_ifc4_source(out.text.as_str()).unwrap();
    let session = tomo_nurbs::brep::v2::session::KernelSessionV2::import_checkpoint_json(
        "cold-multiple-openings",
        bundle.checkpoint(),
    )
    .unwrap();
    assert_eq!(session.entities().count(), 4);
    assert_eq!(
        measure(
            session
                .body(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    wall.body_id.0.clone()
                ))
                .unwrap()
        )
        .unwrap()
        .volume,
        36.
    );
    if let Ok(path) = std::env::var("TOMO_CAD2BIM_MULTI_OPENINGS_PROOF") {
        std::fs::write(path, &out.text).unwrap();
    }
}

#[test]
fn cad2bim_local_file_uses_native_batch_capacity_not_inline_cap() {
    let mut m = model(Plane::xy());
    m.materials.clear();
    m.occurrences.clear();
    let bodies = (0..65u64)
        .map(|i| {
            let mut p = Plane::xy();
            p.origin.x = i as f64 * 4.;
            create_box(
                BodyId(format!("column-{i}")),
                RigidPlacement::try_from(p).unwrap(),
                0.5,
                0.5,
                3.,
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    for (i, b) in bodies.iter().enumerate() {
        m.occurrences.push(Ifc4Occurrence {
            predefined_type: None,
            object_type: None,
            body_id: b.id.clone(),
            uuid: u(1000 + i as u64),
            name: b.id.0.clone(),
            storey_id: "storey".into(),
            containment_uuid: u(2000 + i as u64),
            class: Ifc4ElementClass::Column,
            layer: None,
            material: None,
            quantity: None,
        });
    }
    let spf = write_ifc4(&m, &bodies.iter().collect::<Vec<_>>())
        .unwrap()
        .text;
    assert!(
        prepare_ifc4_source(spf.as_str()).is_err(),
        "bounded inline source contract should remain unchanged"
    );
    let local = prepare_ifc_local_file_source(spf.as_str()).unwrap();
    assert_eq!(local.source_spf(), spf);
    let cold = tomo_nurbs::brep::v2::session::KernelSessionV2::import_checkpoint_json(
        "local-ifc-roundtrip",
        local.checkpoint(),
    )
    .unwrap();
    assert_eq!(cold.entities().count(), 65);
    assert_eq!(cold.history_depths().0, 1);
    assert_eq!(local.model().occurrences.len(), 65);
}

#[test]
fn planar_facets_preserve_native_pitched_plate_loops_and_semantics() {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let ring = |points: &[[f64; 2]]| {
        points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| ProfileSegment::Line { start: *a, end: *b })
            .collect()
    };
    let inv = 1.0 / 5.0_f64.sqrt();
    let p = PlanarProfile {
        frame: Plane {
            origin: Vec3::new(0., 0., 2.),
            x_axis: Vec3::new(2. * inv, 0., inv),
            y_axis: Vec3::unit_y(),
            normal: Vec3::new(-inv, 0., 2. * inv),
        },
        outer: ring(&[[0., 0.], [4., 0.], [4., 3.], [0., 3.]]),
        holes: vec![ring(&[[1., 1.], [1., 2.], [2., 2.], [2., 1.]])],
    };
    let b =
        create_extrude_profile(BodyId("panel".into()), &p, Vec3::new(0., 0., -0.25), 1e-9).unwrap();
    let mut m = model(Plane::xy());
    m.occurrences[0].class = Ifc4ElementClass::Roof;
    m.occurrences[0].quantity = None;
    let result = write_ifc4_mixed(
        &m,
        &[&b],
        &[Ifc4ProfileBinding {
            body_id: b.id.clone(),
            profile: Ifc4OccurrenceProfile::PlanarFacets,
        }],
        &[],
    )
    .unwrap();
    assert!(result.text.contains("IFCFACETEDBREP("));
    assert!(result.text.contains("IFCFACEBOUND("));
    assert!(!result.text.contains("IFCTRIANGULATEDFACESET("));
    // Existing strict profiles are not silently widened.
    assert!(read_ifc4(&result.text).is_err());
    let cold = read_ifc4_planar_exchange(&result.text).unwrap();
    assert_eq!(cold.model.occurrences[0].class, Ifc4ElementClass::Roof);
    assert_eq!(cold.bodies[0].faces.len(), b.faces.len());
    assert_eq!(cold.bodies[0].loops.len(), b.loops.len());
    assert_eq!(cold.bodies[0].vertices.len(), b.vertices.len());
    let source_measure = tomo_nurbs::brep::v2::measure::measure(&b).unwrap();
    let cold_measure = tomo_nurbs::brep::v2::measure::measure(&cold.bodies[0]).unwrap();
    assert!((source_measure.volume - cold_measure.volume).abs() < 1e-9);
}

#[test]
fn logical_planar_wall_actual_notch_hole_and_filling_partition() {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let ring = |p: &[[f64; 2]]| {
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| ProfileSegment::Line { start: *a, end: *b })
            .collect()
    };
    let chart = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    let host = create_extrude_profile(
        BodyId("wall".into()),
        &PlanarProfile {
            frame: chart,
            outer: ring(&[
                [0., 0.],
                [1., 0.],
                [1., 2.],
                [2., 2.],
                [2., 0.],
                [5., 0.],
                [5., 3.],
                [0., 3.],
            ]),
            holes: vec![ring(&[[3., 1.], [3., 2.], [4., 2.], [4., 1.]])],
        },
        Vec3::new(0., 0.25, 0.),
        1e-9,
    )
    .unwrap();
    let cutter = |id: &str, origin: Vec3, dx, dy, dz| {
        let p = Plane {
            origin,
            ..Plane::xy()
        };
        create_box(
            BodyId(id.into()),
            RigidPlacement::try_from(p).unwrap(),
            dx,
            dy,
            dz,
        )
        .unwrap()
    };
    let door = cutter("door-cut", Vec3::new(1., 0., 0.), 1., 0.25, 2.);
    let window = cutter("window-cut", Vec3::new(3., 0., 1.), 1., 0.25, 1.);
    let panel = cutter(
        "door-fill",
        Vec3::new(1.125, 0.0625, 0.125),
        0.75,
        0.125,
        1.75,
    );
    let bodies = [&host, &door, &window, &panel];
    let factors = bodies
        .iter()
        .map(|b| (b.id.clone(), vec![b.placement.frame()]))
        .collect();
    let host_id = u(600);
    let panel_id = u(601);
    let groups = [
        Ifc4LogicalProduct {
            uuid: host_id.clone(),
            body_ids: vec![host.id.clone()],
        },
        Ifc4LogicalProduct {
            uuid: panel_id.clone(),
            body_ids: vec![panel.id.clone()],
        },
    ];
    let openings = [
        Ifc4LogicalOpening {
            uuid: u(602),
            cutter_body_id: door.id.clone(),
            host_product_uuid: host_id.clone(),
            void_relation_uuid: u(603),
            filling_product_uuid: Some(panel_id),
            fill_relation_uuid: Some(u(604)),
        },
        Ifc4LogicalOpening {
            uuid: u(605),
            cutter_body_id: window.id.clone(),
            host_product_uuid: host_id,
            void_relation_uuid: u(606),
            filling_product_uuid: None,
            fill_relation_uuid: None,
        },
    ];
    let proof = verify_logical_net_openings(&bodies, &factors, &groups, &openings).unwrap();
    assert_eq!(proof[0].actual_host_parts, 1);
    assert!(proof[0].actual_host_material_cells > 1);
    assert_eq!(proof[0].actual_cutters, 2);
    assert!(
        proof[0].raw_gross_partition_residual_m3.abs() < 1e-9
            && proof[0].raw_pair_overlap_m3 < 1e-9
    );
    // A real cutter shifted into actual wall material must not be linked.
    let mut shifted = factors.clone();
    shifted.get_mut(&door.id).unwrap()[0].origin.x += 0.125;
    assert!(verify_logical_net_openings(&bodies, &shifted, &groups, &openings).is_err());
}

#[test]
fn factorized_native_import_preserves_wall_and_auxiliary_opening_relationships() {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let ring = |p: &[[f64; 2]]| {
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| ProfileSegment::Line { start: *a, end: *b })
            .collect()
    };
    let chart = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    let host = create_extrude_profile(
        BodyId("wall".into()),
        &PlanarProfile {
            frame: chart,
            outer: ring(&[
                [0., 0.],
                [1., 0.],
                [1., 2.],
                [2., 2.],
                [2., 0.],
                [5., 0.],
                [5., 3.],
                [0., 3.],
            ]),
            holes: vec![ring(&[[3., 1.], [3., 2.], [4., 2.], [4., 1.]])],
        },
        Vec3::new(0., 0.25, 0.),
        1e-9,
    )
    .unwrap();
    let cutter = |id: &str, origin: Vec3, dx, dy, dz| {
        let p = Plane {
            origin,
            ..Plane::xy()
        };
        create_box(
            BodyId(id.into()),
            RigidPlacement::try_from(p).unwrap(),
            dx,
            dy,
            dz,
        )
        .unwrap()
    };
    let door = cutter("door-cut", Vec3::new(1., 0., 0.), 1., 0.25, 2.);
    let window = cutter("window-cut", Vec3::new(3., 0., 1.), 1., 0.25, 1.);
    let panel = cutter(
        "door-fill",
        Vec3::new(1.125, 0.0625, 0.125),
        0.75,
        0.125,
        1.75,
    );
    let bodies = [&host, &door, &window, &panel];
    let factors = bodies
        .iter()
        .map(|b| (b.id.clone(), vec![b.placement.frame()]))
        .collect();
    let host_id = u(600);
    let panel_id = u(601);
    let groups = [
        Ifc4LogicalProduct {
            uuid: host_id.clone(),
            body_ids: vec![host.id.clone()],
        },
        Ifc4LogicalProduct {
            uuid: panel_id.clone(),
            body_ids: vec![panel.id.clone()],
        },
    ];
    let openings = [
        Ifc4LogicalOpening {
            uuid: u(602),
            cutter_body_id: door.id.clone(),
            host_product_uuid: host_id.clone(),
            void_relation_uuid: u(603),
            filling_product_uuid: Some(panel_id),
            fill_relation_uuid: Some(u(604)),
        },
        Ifc4LogicalOpening {
            uuid: u(605),
            cutter_body_id: window.id.clone(),
            host_product_uuid: host_id,
            void_relation_uuid: u(606),
            filling_product_uuid: None,
            fill_relation_uuid: None,
        },
    ];
    let proof = verify_logical_net_openings(&bodies, &factors, &groups, &openings).unwrap();
    assert_eq!(proof[0].actual_host_parts, 1);
    assert!(proof[0].actual_host_material_cells > 1);
    assert_eq!(proof[0].actual_cutters, 2);
    assert!(
        proof[0].raw_gross_partition_residual_m3.abs() < 1e-9
            && proof[0].raw_pair_overlap_m3 < 1e-9
    );
    let mut local_bodies = bodies.iter().map(|b| (*b).clone()).collect::<Vec<_>>();
    for body in &mut local_bodies {
        body.placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    }
    let mut m = model(Plane::xy());
    m.materials.clear();
    m.occurrences = local_bodies
        .iter()
        .enumerate()
        .map(|(i, b)| Ifc4Occurrence {
            body_id: b.id.clone(),
            uuid: u(700 + i as u64),
            name: b.id.0.clone(),
            storey_id: "storey".into(),
            containment_uuid: u(800 + i as u64),
            class: if b.id == door.id || b.id == window.id {
                Ifc4ElementClass::BuildingElementProxy
            } else if b.id == panel.id {
                Ifc4ElementClass::Door
            } else {
                Ifc4ElementClass::Wall
            },
            predefined_type: None,
            object_type: None,
            layer: None,
            material: None,
            quantity: None,
        })
        .collect();
    let profiles = local_bodies
        .iter()
        .map(|b| Ifc4ProfileBinding {
            body_id: b.id.clone(),
            profile: Ifc4OccurrenceProfile::PlanarFacets,
        })
        .collect::<Vec<_>>();
    let local =
        write_ifc4_mixed(&m, &local_bodies.iter().collect::<Vec<_>>(), &profiles, &[]).unwrap();
    let (source, count) =
        compose_factorized_logical_exchange_with_openings(&local, &m, &factors, &groups, &openings)
            .unwrap();
    assert_eq!(count, 2);
    assert!(read_ifc4(&source).is_err());
    let actual = read_factorized_ifc_document(&source).unwrap();
    assert_eq!(actual.products.len(), 2);
    assert_eq!(actual.leaf_body_count, 2);
    assert_eq!(actual.openings.len(), 2);
    assert_eq!(
        actual
            .openings
            .iter()
            .filter(|o| o.fill_native_root_id.is_some())
            .count(),
        1
    );
    assert_eq!(actual.opening_net_proofs[0].actual_host_parts, 1);
    assert_eq!(actual.opening_net_proofs[0].actual_cutters, 2);
    assert!((actual.opening_net_proofs[0].net_material_volume_m3 - 3.).abs() < 1e-9);
    assert_eq!(
        actual.opening_net_proofs[0].net_material_bbox_m,
        [[0., 0., 0.], [5., 0.25, 3.]]
    );
    let lint = lint_ifc(&source);
    assert_eq!(lint.status, LintStatus::Verified, "{:?}", lint.issues);
    let wall = lint
        .products
        .iter()
        .find(|p| p.class == "IFCWALL")
        .unwrap()
        .geometry
        .as_ref()
        .unwrap();
    assert_eq!(wall.volume_basis, "native_material_after_openings");
    assert_eq!(wall.native_part_count, Some(1));
    assert!((wall.volume_m3 - 3.).abs() < 1e-9);
    assert_eq!(wall.bbox_m, [[0., 0., 0.], [5., 0.25, 3.]]);
    assert_eq!(lint.levels[0].physical_body_count, 2); // wall and door filling, not cutters
    let cold = tomo_nurbs::brep::v2::session::KernelSessionV2::import_checkpoint_json(
        "opening-cold",
        &actual.checkpoint,
    )
    .unwrap();
    assert_eq!(cold.document_graph().unwrap().objects.len(), 2);
    let exchange = reexport_factorized_ifc_document(&actual, &cold).unwrap();
    let reopened = read_factorized_ifc_document(&exchange).unwrap();
    assert_eq!(reopened.openings.len(), actual.openings.len());
    assert!(actual
        .openings
        .iter()
        .all(|p| reopened
            .openings
            .iter()
            .any(|q| p.opening_global_id == q.opening_global_id
                && p.void_relation_global_id == q.void_relation_global_id
                && p.fill_relation_global_id == q.fill_relation_global_id
                && p.host_native_root_id == q.host_native_root_id
                && p.fill_native_root_id == q.fill_native_root_id)));
    for opening in &actual.openings {
        assert!(!actual
            .products
            .iter()
            .flat_map(|p| p.parts.iter())
            .any(|p| p.native_body_id == opening.native_cutter.id));
        assert!(actual
            .products
            .iter()
            .any(|p| p.native_root_id == opening.host_native_root_id));
    }
}
