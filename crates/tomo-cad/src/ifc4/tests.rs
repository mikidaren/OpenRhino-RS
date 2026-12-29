use super::*;
use tomo_nurbs::brep::v2::primitives::{create_box, create_sphere};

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
fn canonical_uuid_vectors_and_invalid_identity() {
    assert_eq!(encode_number(0), "0000000000000000000000");
    assert_eq!(
        ifc_guid("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap(),
        "3$$$$$$$$$$$$$$$$$$$$$"
    );
    assert_eq!(
        ifc_guid("00112233-4455-6677-8899-aabbccddeeff").unwrap(),
        "004I8pH5LcTuYPghlCtUx$"
    );
    assert_eq!(
        ifc_guid("f81d4fae-7dec-11d0-a765-00a0c91e6bf6").unwrap(),
        "3u7K_kVUmHqATb0A397cls"
    );
    for s in [
        "00000000-0000-0000-0000-000000000000",
        "00112233445566778899aabbccddeeff",
        "00112233-4455-6677-8899-aabbccddeezz",
    ] {
        assert!(ifc_guid(s).is_err());
    }
}
#[test]
fn spf_bounds_and_reference_validation_and_escaped_labels() {
    let mut w = Spf::new();
    assert!(w.entity("IFCFACE", "(#1)").is_err());
    assert!(w.entity("IFCFACE", "(1));#2=IFCFAKE(").is_err());
    let p = w.entity("IFCCARTESIANPOINT", "(0.,0.,0.)").unwrap();
    assert_eq!(p.row(), 1);
    assert_eq!(
        string("墙 O'Neil \\ 😀 #1;").unwrap(),
        "'\\X2\\5899\\X0\\ O''Neil \\X2\\005C\\X0\\ \\X4\\0001F600\\X0\\ #1;'"
    );
    w.entity(
        "IFCMATERIAL",
        format!("{},$,$", string("a';#42=b").unwrap()),
    )
    .unwrap();
    assert!(string("x\ny").is_err());
    assert!(string(&"a".repeat(256)).is_err());
    assert!(real(f64::NAN).is_err());
    for x in [
        0.,
        -0.,
        1e-9,
        1e8,
        1.2,
        5. / 1024.,
        f64::MIN_POSITIVE,
        f64::MAX,
    ] {
        let y = real(x).unwrap().parse::<f64>().unwrap();
        assert_eq!(x.to_bits(), y.to_bits());
    }
}
#[test]
fn actual_semantic_graph_world_pose_quantities_and_repeatable_bytes() {
    for d in [0., 1e7, 1e8] {
        let p = pose(d);
        let b = body(p);
        let pristine = b.clone();
        let mut m = model(p);
        let rel = relative(p, b.placement.frame()).unwrap();
        assert_eq!(rel.origin, Vec3::new(5. / 1024., 0., 0.));
        assert_eq!(rel.x_axis, Vec3::unit_x());
        let x = write_ifc4(&m, &[&b]).unwrap();
        assert_eq!(x.occurrences.len(), 1);
        let r = &x.occurrences[0];
        assert_eq!(r.source_body_id, b.id);
        assert_eq!(r.global_id, ifc_guid(&u(8)).unwrap());
        assert_eq!(r.geometry_kind, Ifc4GeometryKind::FacetedBrep);
        assert_eq!(r.volume_m3, Some(10. / 1024.));
        assert_eq!(r.surface_area_m2, Some(4. + 30. / 1024.));
        assert_eq!(x.text.matches("=IFCPROJECT(").count(), 1);
        assert_eq!(x.text.matches("=IFCRELAGGREGATES(").count(), 3);
        assert_eq!(
            x.text
                .matches("=IFCRELCONTAINEDINSPATIALSTRUCTURE(")
                .count(),
            1
        );
        assert_eq!(x.text.matches("=IFCRELASSOCIATESMATERIAL(").count(), 1);
        assert_eq!(x.text.matches("=IFCQUANTITYVOLUME(").count(), 1);
        assert_eq!(x.text.matches("=IFCQUANTITYAREA(").count(), 1);
        assert!(x.text.contains("FILE_SCHEMA(('IFC4'));") && x.text.contains("=IFCFACETEDBREP("));
        assert!(!x.text.contains("IFCTRIANGULATEDFACESET"));
        assert!(x.text.contains(&format!("#{}=IFCWALL(", r.product_row)));
        assert!(x.text.contains(&format!(
            "#{}=IFCPRODUCTDEFINITIONSHAPE(",
            r.representation_row
        )));
        m.spatial.reverse();
        assert_eq!(write_ifc4(&m, &[&b]).unwrap().text, x.text);
        assert_eq!(b, pristine);
        for (cl, name) in [
            (Ifc4ElementClass::Slab, "IFCSLAB"),
            (Ifc4ElementClass::Roof, "IFCROOF"),
            (
                Ifc4ElementClass::BuildingElementProxy,
                "IFCBUILDINGELEMENTPROXY",
            ),
        ] {
            m.occurrences[0].class = cl;
            assert!(write_ifc4(&m, &[&b])
                .unwrap()
                .text
                .contains(&format!("={name}(")));
        }
        if let Some(dir) = std::env::var_os("TOMO_G4_IFC_WITNESS_DIR") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("survey-{d}.ifc")),
                x.text,
            )
            .unwrap();
        }
    }
}
#[test]
fn metadata_cannot_fabricate_or_duplicate_or_omit_geometry() {
    let p = Plane::xy();
    let b = body(p);
    let mut m = model(p);
    m.occurrences[0].material = None;
    m.materials.clear();
    m.occurrences[0].quantity = None;
    let x = write_ifc4(&m, &[&b]).unwrap();
    assert!(!x.text.contains("IFCRELASSOCIATESMATERIAL") && !x.text.contains("IFCELEMENTQUANTITY"));
    assert_eq!(x.occurrences[0].volume_m3, None);
    let mut dup = m.clone();
    dup.occurrences[0].containment_uuid = dup.project.uuid.clone();
    assert!(write_ifc4(&dup, &[&b]).is_err());
    let mut invalid = m.clone();
    invalid.spatial[2].parent_id = "storey".into();
    assert!(write_ifc4(&invalid, &[&b]).is_err());
    let mut missing = m.clone();
    missing.occurrences[0].storey_id = "site".into();
    assert!(write_ifc4(&missing, &[&b]).is_err());
    let mut bad = m.clone();
    bad.occurrences[0].name = "".into();
    assert!(write_ifc4(&bad, &[&b]).is_err());
    assert!(write_ifc4(&m, &[&b, &b]).is_err());
    let other = create_sphere(b.id.clone(), RigidPlacement::try_from(p).unwrap(), 1.).unwrap();
    assert!(matches!(
        write_ifc4(&m, &[&other]),
        Err(Ifc4Error::Unsupported(_))
    ));
    // Parent difference not representable in one f64 is refused instead
    // of rounding a 5 mm source offset into an unrelated world position.
    let shifted = Plane {
        origin: Vec3::new(1e8, 0., 0.),
        ..p
    };
    let child = Plane {
        origin: Vec3::new(0.005, 0., 0.),
        ..p
    };
    assert!(relative(shifted, child).is_err());
}

#[test]
fn multiple_source_bodies_multiple_storeys_share_only_explicit_material() {
    use tomo_nurbs::brep::v2::primitives::create_cylinder;
    let p = pose(1e7);
    let b = body(p);
    let mut m = model(p);
    let upper = Plane {
        origin: p.origin + p.normal * 4.,
        ..p
    };
    m.spatial.push(Ifc4Spatial {
        id: "upper".into(),
        uuid: u(13),
        name: "Upper".into(),
        parent_id: "building".into(),
        aggregation_uuid: u(14),
        kind: Ifc4SpatialKind::Storey,
        world_frame: upper,
    });
    let c = create_cylinder(
        BodyId("roof-source".into()),
        RigidPlacement::try_from(upper).unwrap(),
        2.,
        5.,
    )
    .unwrap();
    m.occurrences.push(Ifc4Occurrence {
        predefined_type: None,
        object_type: None,
        body_id: c.id.clone(),
        uuid: u(15),
        name: "Explicit roof".into(),
        storey_id: "upper".into(),
        containment_uuid: u(16),
        class: Ifc4ElementClass::Roof,
        layer: None,
        material: Some(Ifc4MaterialBinding {
            material_id: "brick".into(),
            relation_uuid: u(17),
        }),
        quantity: Some(Ifc4QuantityRequest {
            set_uuid: u(18),
            relation_uuid: u(19),
            volume: true,
            surface_area: true,
        }),
    });
    let x = write_ifc4(&m, &[&b, &c]).unwrap();
    assert_eq!(x.text.matches("=IFCMATERIAL(").count(), 1);
    assert_eq!(x.text.matches("=IFCRELASSOCIATESMATERIAL(").count(), 2);
    assert_eq!(
        x.text
            .matches("=IFCRELCONTAINEDINSPATIALSTRUCTURE(")
            .count(),
        2
    );
    assert_eq!(x.text.matches("=IFCBUILDINGSTOREY(").count(), 2);
    let r = &x.occurrences[1];
    assert_eq!(r.source_body_id, c.id);
    assert_eq!(r.class, Ifc4ElementClass::Roof);
    assert_eq!(r.storey_id, "upper");
    assert_eq!(r.geometry_kind, Ifc4GeometryKind::ExtrudedCircle);
    assert_eq!(r.material_id.as_deref(), Some("brick"));
    assert_eq!(r.quantity_method, Some("certified_local_analytic_brep"));
    assert_eq!(r.world_frame, upper);
    assert_eq!(r.relative_frame, Plane::xy());
    assert!((r.volume_m3.unwrap() - 20. * std::f64::consts::PI).abs() < 1e-10);
    assert!((r.surface_area_m2.unwrap() - 28. * std::f64::consts::PI).abs() < 1e-10);
    m.occurrences.reverse();
    m.spatial.reverse();
    let y = write_ifc4(&m, &[&c, &b]).unwrap();
    assert_eq!(x.text, y.text);
    assert_eq!(x.occurrences, y.occurrences);
    if let Some(dir) = std::env::var_os("TOMO_G4_IFC_WITNESS_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("multi-storey-box-cylinder.ifc"),
            x.text,
        )
        .unwrap();
    }
}

fn cardinal_prism(id: &str, a: [f64; 3], b: [f64; 3]) -> BrepBodyV2 {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let corners = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., a[2]),
                ..Plane::xy()
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., b[2] - a[2]),
        1e-9,
    )
    .unwrap()
}
fn doorway() -> (BrepBodyV2, String) {
    use tomo_nurbs::brep::v2::{
        boolean::ops::BooleanOpV2,
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    let a = cardinal_prism("panel", [0., 0., 0.], [8., 1., 3.75]);
    let b = cardinal_prism("tool", [2., -1., 0.], [5., 3., 2.]);
    let mut s = KernelSessionV2::new("ifc-real-g3-door").unwrap();
    s.import_bodies_atomic_at(0, vec![a, b]).unwrap();
    s.execute(KernelCommandV2::Boolean {
        operation: BooleanOpV2::Difference,
        left: BodyId("panel".into()),
        right: BodyId("tool".into()),
    })
    .unwrap();
    (
        s.body(&EntityIdV2("panel".into())).unwrap().clone(),
        s.export_checkpoint_json().unwrap(),
    )
}
#[test]
fn optional_cardinal_profile_real_nonconvex_doorway_and_strict_default() {
    let (b, checkpoint) = doorway();
    let snapshot = b.clone();
    let m = model(Plane::xy());
    assert_eq!(
        (b.vertices.len(), b.edges.len(), b.faces.len()),
        (24, 40, 18)
    );
    assert!(
        write_ifc4(&m, &[&b]).is_err(),
        "ordinary trivalent convex scope must stay unchanged"
    );
    let out = write_ifc4_with_cardinal_facets(&m, &[&b]).unwrap();
    assert_eq!(out.text.matches("=IFCPOLYLOOP(").count(), 18);
    assert_eq!(out.text.matches("=IFCFACEOUTERBOUND(").count(), 18);
    assert_eq!(out.text.matches("=IFCFACETEDBREP(").count(), 1);
    assert!(
        !out.text.contains("IFCTRIANGULATEDFACESET") && !out.text.contains("IFCPOLYGONALFACESET")
    );
    assert_eq!(out.occurrences[0].volume_m3, Some(24.));
    assert_eq!(b, snapshot);
    if let Some(dir) = std::env::var_os("TOMO_G4_ORTHOGONAL_WITNESS") {
        std::fs::write(
            std::path::Path::new(&dir).join("cardinal-doorway.ifc"),
            out.text,
        )
        .unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("cardinal-doorway-source-checkpoint.json"),
            checkpoint,
        )
        .unwrap();
    }
}
#[test]
fn optional_cardinal_profile_refuses_corrupt_geometry_and_inner_holes() {
    use tomo_nurbs::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        Orientation, PCurve2D, Surface3D,
    };
    let (b, _) = doorway();
    let m = model(Plane::xy());
    let mut drift = b.clone();
    let PCurve2D::Line { start, .. } = &mut drift.coedges[0].pcurve else {
        unreachable!()
    };
    start[0] = start[0].next_up();
    assert!(write_ifc4_with_cardinal_facets(&m, &[&drift]).is_err());
    let mut wrong = b.clone();
    wrong.faces[0].orientation = if wrong.faces[0].orientation == Orientation::Forward {
        Orientation::Reversed
    } else {
        Orientation::Forward
    };
    assert!(write_ifc4_with_cardinal_facets(&m, &[&wrong]).is_err());
    let mut dup = b.clone();
    dup.shells[0].faces.push(dup.faces[0].id.clone());
    assert!(write_ifc4_with_cardinal_facets(&m, &[&dup]).is_err());
    let mut bad = b.clone();
    let Surface3D::Plane { frame } = &mut bad.faces[0].surface else {
        unreachable!()
    };
    frame.origin.x = frame.origin.x.next_up();
    assert!(write_ifc4_with_cardinal_facets(&m, &[&bad]).is_err());
    let stock = cardinal_prism("panel", [0., 0., 0.], [8., 1., 3.75]);
    let inner = cardinal_prism("window", [2., -1., 1.], [5., 3., 2.]);
    let hole = boolean_op(&stock, &inner, BooleanOpV2::Difference, 1e-9).unwrap();
    assert!(
        hole.bodies[0]
            .faces
            .iter()
            .any(|f| !f.inner_loops.is_empty())
            || hole.bodies[0].vertices.len() as isize - hole.bodies[0].edges.len() as isize
                + hole.bodies[0].faces.len() as isize
                != 2
    );
    assert!(write_ifc4_with_cardinal_facets(&m, &[&hole.bodies[0]]).is_err());
}

#[test]
fn optional_cardinal_profile_generic_nonconvex_union_not_doorway() {
    use tomo_nurbs::brep::v2::boolean::ops::{boolean_op, BooleanOpV2};
    let a = cardinal_prism("panel", [-1.5, -2., 0.], [6., 3.5, 3.75]);
    let b = cardinal_prism("cross", [0.75, -3.25, 1.25], [3.75, 4.25, 3.]);
    let result = boolean_op(&a, &b, BooleanOpV2::Union, 1e-9).unwrap();
    assert_eq!(result.bodies.len(), 1);
    let body = &result.bodies[0];
    let mut m = model(Plane::xy());
    m.occurrences[0].body_id = body.id.clone();
    assert!(write_ifc4(&m, &[body]).is_err());
    let x = write_ifc4_with_cardinal_facets(&m, &[body]).unwrap();
    assert_eq!(x.text.matches("=IFCPOLYLOOP(").count(), body.faces.len());
    let expected = (7.5 * 5.5 * 3.75) + (3. * 7.5 * 1.75) - (3. * 5.5 * 1.75);
    assert!((x.occurrences[0].volume_m3.unwrap() - expected).abs() < 1e-9);
    if let Some(dir) = std::env::var_os("TOMO_G4_ORTHOGONAL_WITNESS") {
        let mut source =
            tomo_nurbs::brep::v2::session::KernelSessionV2::new("ifc-cardinal-cross-source")
                .unwrap();
        source
            .import_bodies_atomic_at(0, vec![body.clone()])
            .unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("cardinal-cross-union.ifc"),
            x.text,
        )
        .unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("cardinal-cross-union-source-checkpoint.json"),
            source.export_checkpoint_json().unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn presentation_layer_groups_real_shape_representations_without_guessing() {
    let p = Plane::xy();
    let b = body(p);
    let other = create_box(
        BodyId("other-body".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(4., 0., 0.),
            ..p
        })
        .unwrap(),
        2.,
        2.,
        1.,
    )
    .unwrap();
    let mut m = model(p);
    let mut second = m.occurrences[0].clone();
    second.body_id = other.id.clone();
    second.uuid = u(30);
    second.containment_uuid = u(31);
    second.class = Ifc4ElementClass::Slab;
    second.name = "Explicit slab".into();
    second.material = None;
    second.quantity = None;
    m.occurrences.push(second);
    let unchanged = write_ifc4(&m, &[&b, &other]).unwrap();
    assert!(!unchanged.text.contains("IFCPRESENTATIONLAYERASSIGNMENT"));
    assert!(unchanged.occurrences.iter().all(|x| x.layer_id.is_none()));
    let layer = Ifc4Layer {
        id: "explicit-layer-1".into(),
        name: "A-构件 O'Neil".into(),
        identifier: Some("layer-uuid-by-user".into()),
    };
    for x in &mut m.occurrences {
        x.layer = Some(layer.clone());
    }
    let result = write_ifc4(&m, &[&b, &other]).unwrap();
    let r = &result.occurrences;
    assert_eq!(r.len(), 2);
    for row in r {
        assert_eq!(row.layer_id.as_deref(), Some(layer.id.as_str()));
        assert_eq!(row.layer_name.as_deref(), Some(layer.name.as_str()));
        assert_eq!(row.layer_identifier, layer.identifier);
        assert_ne!(row.representation_row, row.shape_representation_row);
        assert!(result.text.contains(&format!(
            "#{}=IFCSHAPEREPRESENTATION(",
            row.shape_representation_row
        )));
    }
    let expected = format!(
        "=IFCPRESENTATIONLAYERASSIGNMENT({},$,(#{},#{}),{});",
        string(&layer.name).unwrap(),
        r[0].shape_representation_row,
        r[1].shape_representation_row,
        string(layer.identifier.as_ref().unwrap()).unwrap()
    );
    assert_eq!(
        result
            .text
            .matches("=IFCPRESENTATIONLAYERASSIGNMENT(")
            .count(),
        1
    );
    assert!(result.text.contains(&expected));
    assert!(!result.text.contains("IFCPRESENTATIONLAYERWITHSTYLE"));
    m.occurrences.reverse();
    assert_eq!(write_ifc4(&m, &[&other, &b]).unwrap().text, result.text);
    let mut conflicting = m.clone();
    conflicting.occurrences[0].layer.as_mut().unwrap().name = "other claim".into();
    assert!(matches!(
        write_ifc4(&conflicting, &[&b, &other]),
        Err(Ifc4Error::Invalid(_))
    ));
    let mut ambiguous = m.clone();
    ambiguous.occurrences[0].layer.as_mut().unwrap().id = "different-id".into();
    assert!(write_ifc4(&ambiguous, &[&b, &other]).is_err());
    ambiguous.occurrences[0].layer.as_mut().unwrap().name = "different-name".into();
    assert!(write_ifc4(&ambiguous, &[&b, &other]).is_err()); // duplicate explicit identifier
    ambiguous.occurrences[0].layer.as_mut().unwrap().identifier = None;
    let separate = write_ifc4(&ambiguous, &[&b, &other]).unwrap();
    assert_eq!(
        separate
            .text
            .matches("=IFCPRESENTATIONLAYERASSIGNMENT(")
            .count(),
        2
    );
    let mut bad = m.clone();
    bad.occurrences[0].layer.as_mut().unwrap().id = "site".into();
    assert!(write_ifc4(&bad, &[&b, &other]).is_err());
    if let Some(dir) = std::env::var_os("TOMO_G4_LAYER_WITNESS_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("shared-layer-two-bodies.ifc"),
            result.text,
        )
        .unwrap();
    }
}

#[test]
fn explicit_layer_assignment_applies_to_opt_in_cardinal_doorway_only() {
    let (b, checkpoint) = doorway();
    let mut m = model(Plane::xy());
    m.occurrences[0].layer = Some(Ifc4Layer {
        id: "wall-layer".into(),
        name: "A-WALL-门洞".into(),
        identifier: None,
    });
    assert!(write_ifc4(&m, &[&b]).is_err());
    let x = write_ifc4_with_cardinal_facets(&m, &[&b]).unwrap();
    let r = &x.occurrences[0];
    assert_eq!(r.layer_id.as_deref(), Some("wall-layer"));
    assert_eq!(r.layer_name.as_deref(), Some("A-WALL-门洞"));
    assert!(r.layer_identifier.is_none());
    assert!(x.text.contains(&format!(
        "=IFCPRESENTATIONLAYERASSIGNMENT({},$,(#{}),$);",
        string(r.layer_name.as_ref().unwrap()).unwrap(),
        r.shape_representation_row
    )));
    assert!(x.text.contains(&format!(
        "#{}=IFCSHAPEREPRESENTATION(",
        r.shape_representation_row
    )));
    assert_eq!(r.volume_m3, Some(24.));
    assert_eq!(r.surface_area_m2, Some(75.5));
    if let Some(dir) = std::env::var_os("TOMO_G4_LAYER_WITNESS_DIR") {
        let dir = std::path::Path::new(&dir);
        std::fs::write(dir.join("cardinal-doorway-layer.ifc"), x.text).unwrap();
        std::fs::write(
            dir.join("cardinal-doorway-layer-checkpoint.json"),
            checkpoint,
        )
        .unwrap();
    }
}

#[test]
fn bounded_ifc4_import_indexes_large_certified_relationship_graph() {
    let mut m = model(Plane::xy());
    let prototype = m.occurrences.pop().unwrap();
    let mut bodies = Vec::new();
    for i in 0..384 {
        let id = BodyId(format!("wall-{i}"));
        let frame = Plane {
            origin: Vec3::new(i as f64 * 4., 0., 0.),
            ..Plane::xy()
        };
        bodies.push(
            create_box(
                id.clone(),
                RigidPlacement::try_from(frame).unwrap(),
                2.,
                1.,
                0.25,
            )
            .unwrap(),
        );
        let mut occurrence = prototype.clone();
        let uuid = 100 + i as u64 * 5;
        occurrence.body_id = id;
        occurrence.uuid = u(uuid);
        occurrence.containment_uuid = u(uuid + 1);
        occurrence.material.as_mut().unwrap().relation_uuid = u(uuid + 2);
        let quantity = occurrence.quantity.as_mut().unwrap();
        quantity.set_uuid = u(uuid + 3);
        quantity.relation_uuid = u(uuid + 4);
        m.occurrences.push(occurrence);
    }

    let refs = bodies.iter().collect::<Vec<_>>();
    let spf = write_ifc4(&m, &refs).unwrap().text;
    let rows = spf.lines().filter(|line| line.starts_with('#')).count();
    let relations = spf.matches("=IFCREL").count();
    assert!(
        rows * relations > 8_000_000,
        "rows={rows}; relations={relations}"
    );
    let imported = read_ifc4(&spf).unwrap();
    assert_eq!(imported.bodies.len(), bodies.len());
    assert_eq!(imported.quantities.len(), bodies.len());
    assert!(imported
        .quantities
        .iter()
        .all(|q| q.native_volume_m3 == Some(0.5)));
}

#[test]
fn industrial_ifc_capacity_exports_and_cold_reads_all_native_products() {
    // Generic 12-floor building inventory, not a byte-padding fixture. Every
    // component contributes its own exact closed solid, location, quantities,
    // semantic class, physical material, and assigned presentation layer.
    const PER_FLOOR: usize = 1024;
    const FLOORS: usize = 12;
    const N: usize = PER_FLOOR * FLOORS;
    let mut m = model(Plane::xy());
    m.occurrences.clear();
    let storey = m.spatial.pop().unwrap();
    for floor in 0..FLOORS {
        let n = 100_000 + floor as u64 * 2;
        m.spatial.push(Ifc4Spatial {
            id: format!("storey-{floor}"),
            uuid: u(n),
            name: format!("Level {floor:02}"),
            aggregation_uuid: u(n + 1),
            world_frame: Plane {
                origin: Vec3::new(0., 0., floor as f64 * 4.),
                ..Plane::xy()
            },
            ..storey.clone()
        });
    }
    let mut bodies = Vec::with_capacity(N);
    for i in 0..N {
        let floor = i / PER_FLOOR;
        let slot = i % PER_FLOOR;
        let pos = Plane {
            origin: Vec3::new(
                ((slot % 32) * 5) as f64 + 0.125,
                ((slot / 32) * 5) as f64 + 0.25,
                (floor * 4) as f64 + 0.125,
            ),
            ..Plane::xy()
        };
        let (class, name, w, d, h) = match slot % 4 {
            0 => (Ifc4ElementClass::Wall, "外围护混凝土墙构件", 3., 0.25, 2.5),
            1 => (Ifc4ElementClass::Column, "主体结构钢筋混凝土柱", 0.5, 0.5, 3.),
            2 => (Ifc4ElementClass::Beam, "承重结构预制混凝土梁", 4., 0.5, 0.75),
            _ => (Ifc4ElementClass::Slab, "标准楼层预制混凝土板", 4., 4., 0.25),
        };
        let id = BodyId(format!("structural-{i:05}"));
        bodies.push(
            create_box(id.clone(), RigidPlacement::try_from(pos).unwrap(), w, d, h).unwrap(),
        );
        let n = 1_000_000 + i as u64 * 5;
        m.occurrences.push(Ifc4Occurrence {
            predefined_type: None,
            object_type: None,
            body_id: id,
            uuid: u(n),
            name: format!("{name} / Level {floor:02} Grid {slot:04}"),
            storey_id: format!("storey-{floor}"),
            containment_uuid: u(n + 1),
            class,
            layer: Some(Ifc4Layer {
                id: format!("layer-{floor}"),
                name: format!("Structural level {floor:02}"),
                identifier: Some(format!("STRUCT-L{floor:02}")),
            }),
            material: Some(Ifc4MaterialBinding {
                material_id: "brick".into(),
                relation_uuid: u(n + 2),
            }),
            quantity: Some(Ifc4QuantityRequest {
                set_uuid: u(n + 3),
                relation_uuid: u(n + 4),
                volume: true,
                surface_area: true,
            }),
        });
    }
    let started = std::time::Instant::now();
    let exported = write_ifc4(&m, &bodies.iter().collect::<Vec<_>>()).unwrap();
    let export_ms = started.elapsed().as_millis();
    let bytes = exported.text.len();
    assert!(bytes > 25_000_000, "actual SPF is {bytes} bytes");
    assert_eq!(exported.occurrences.len(), N);
    drop(exported.occurrences);
    drop(bodies);

    let started = std::time::Instant::now();
    let admitted = prepare_ifc_local_file_source(exported.text).unwrap();
    assert_eq!(admitted.source_format(), IfcSourceSchema::Ifc4);
    assert_eq!(admitted.model().occurrences.len(), N);
    assert_eq!(admitted.source_products().len(), N);
    assert_eq!(admitted.quantities().len(), N);
    assert_eq!(admitted.revision(), 1);
    let classes = admitted.model().occurrences.iter().fold([0; 4], |mut counts, o| {
        counts[match o.class {
            Ifc4ElementClass::Wall => 0,
            Ifc4ElementClass::Column => 1,
            Ifc4ElementClass::Beam => 2,
            Ifc4ElementClass::Slab => 3,
            _ => panic!("unexpected exchanged class"),
        }] += 1;
        counts
    });
    assert_eq!(classes, [N / 4; 4]);
    eprintln!(
        "industrial_ifc_capacity products={N} spf_bytes={bytes} checkpoint_bytes={} export_ms={export_ms} cold_import_ms={}",
        admitted.checkpoint().len(), started.elapsed().as_millis()
    );
}

#[test]
fn typed_component_assemblies_preserve_leaf_geometry_and_relationships() {
    // Semantic decomposition of generic exact native test solids. Stairs and
    // curtain/railing assemblies own their children, not a duplicate parent body.
    let mut m = model(Plane::xy());
    m.occurrences.clear();
    m.materials.clear();
    let specs = [
        (Ifc4ElementClass::StairFlight, "STRAIGHT", 0),
        (Ifc4ElementClass::StairFlight, "STRAIGHT", 0),
        (Ifc4ElementClass::Slab, "LANDING", 0),
        (Ifc4ElementClass::Slab, "NOTDEFINED", 0),
        (Ifc4ElementClass::Railing, "HANDRAIL", 0),
        (Ifc4ElementClass::Member, "MULLION", 1),
        (Ifc4ElementClass::Plate, "CURTAIN_PANEL", 1),
        (Ifc4ElementClass::Member, "POST", 2),
        (Ifc4ElementClass::BuildingElementPart, "PRECASTPANEL", 2),
    ];
    let parents = [
        (Ifc4ElementClass::Stair, "TWO_STRAIGHT_RUN_STAIR", None),
        (Ifc4ElementClass::CurtainWall, "USERDEFINED", Some("Glazed curtain wall")),
        (Ifc4ElementClass::Railing, "GUARDRAIL", None),
    ];
    for (index, (class, kind, object_type)) in parents.into_iter().enumerate() {
        let n = 20_000 + (index as u64) * 3;
        m.assemblies.push(Ifc4Assembly {
            uuid: u(n),
            name: format!("Assembly {index}"),
            class,
            predefined_type: Some(kind.into()),
            object_type: object_type.map(str::to_owned),
            storey_id: "storey".into(),
            world_frame: Plane {
                origin: Vec3::new(16. * index as f64, 2., 0.5),
                ..Plane::xy()
            },
            containment_uuid: u(n + 1),
            aggregation_uuid: u(n + 2),
            member_uuids: vec![],
        });
    }
    let mut bodies = Vec::new();
    for (index, (class, kind, parent)) in specs.into_iter().enumerate() {
        let n = 30_000 + (index as u64) * 2;
        let uuid = u(n);
        let id = BodyId(format!("component-{index}"));
        let frame = Plane {
            origin: m.assemblies[parent].world_frame.origin + Vec3::new(index as f64 * 2., 0.25, 1.),
            ..Plane::xy()
        };
        bodies.push(create_box(id.clone(), RigidPlacement::try_from(frame).unwrap(), 1., 0.5, 2.).unwrap());
        m.assemblies[parent].member_uuids.push(uuid.clone());
        m.occurrences.push(Ifc4Occurrence {
            body_id: id,
            uuid,
            name: format!("Exact component {index}"),
            class,
            predefined_type: (kind != "NOTDEFINED").then(|| kind.into()),
            object_type: None,
            storey_id: "storey".into(),
            containment_uuid: String::new(), // no actual direct containment
            material: None,
            quantity: None,
            layer: None,
        });
    }
    let exported = write_ifc4(&m, &bodies.iter().collect::<Vec<_>>()).unwrap();
    assert_eq!(exported.occurrences.len(), bodies.len());
    let parsed = read_spf::parse_spf(&exported.text).unwrap();
    // The three spatial containment relationships belong to parents, never leaves.
    assert_eq!(parsed.rows.values().filter(|r| r.keyword == "IFCRELCONTAINEDINSPATIALSTRUCTURE").count(), 3);
    assert_eq!(parsed.rows.values().filter(|r| r.keyword == "IFCRELAGGREGATES").count(), 6);
    for a in &m.assemblies {
        let gid = ifc_guid(&a.uuid).unwrap();
        let p = parsed.rows.values().find(|row|
            row.keyword == element_keyword(a.class) &&
            row.args.first() == Some(&read_spf::SpfValue::String(gid.clone()))
        ).unwrap();
        assert_eq!(p.args[6], read_spf::SpfValue::Null);
    }
    let cold = read_ifc4(&exported.text).unwrap();
    assert_eq!(cold.model.assemblies.len(), m.assemblies.len());
    assert_eq!(cold.bodies.len(), bodies.len());
    for a in &m.assemblies {
        let actual = cold.model.assemblies.iter().find(|r| r.uuid == a.uuid).unwrap();
        assert_eq!(actual.predefined_type, a.predefined_type);
        assert_eq!(actual.object_type, a.object_type);
        assert_eq!(actual.aggregation_uuid, a.aggregation_uuid);
        assert_eq!(actual.containment_uuid, a.containment_uuid);
        assert_eq!(actual.world_frame, a.world_frame);
        assert_eq!(actual.member_uuids.iter().collect::<BTreeSet<_>>(), a.member_uuids.iter().collect::<BTreeSet<_>>());
    }
    for (i, expected) in m.occurrences.iter().enumerate() {
        let actual = cold.model.occurrences.iter().find(|r| r.uuid == expected.uuid).unwrap();
        assert_eq!(actual.predefined_type, expected.predefined_type);
        let body = cold.bodies.iter().find(|b| b.id == actual.body_id).unwrap();
        assert_eq!(body.placement, bodies[i].placement);
        let parent = m.assemblies.iter().find(|a| a.member_uuids.contains(&expected.uuid)).unwrap();
        assert_eq!(actual.containment_uuid, parent.aggregation_uuid);
        let receipt = exported.occurrences.iter().find(|r| r.source_body_id == bodies[i].id).unwrap();
        assert_eq!(receipt.aggregate_parent_uuid.as_deref(), Some(parent.uuid.as_str()));
    }
    let reexported = write_ifc4(&cold.model, &cold.bodies.iter().collect::<Vec<_>>()).unwrap();
    let recold = read_ifc4(&reexported.text).unwrap();
    assert_eq!(recold.model.assemblies.len(), 3);
    assert_eq!(recold.bodies.len(), bodies.len());

    // Reject only invalid semantics: one real member cannot have two owners,
    // and an IFC4 class may not carry a different class's enumeration.
    let mut invalid = m.clone();
    let duplicate = invalid.assemblies[0].member_uuids[0].clone();
    invalid.assemblies[0].member_uuids.push(duplicate);
    assert!(write_ifc4(&invalid, &bodies.iter().collect::<Vec<_>>()).is_err());
    assert!(validate_predefined_type(Ifc4ElementClass::Slab, Some("GUARDRAIL"), None).is_err());
    assert!(validate_predefined_type(Ifc4ElementClass::CurtainWall, Some("USERDEFINED"), None).is_err());
}
