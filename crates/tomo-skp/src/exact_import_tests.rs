use super::*;
use openskp::model::{CoEdge, Definition, Edge, Face, Instance, Vertex};

fn source_cube() -> Definition {
    let mut d = Definition {
        id: 10,
        guid: "def-box".into(),
        name: "native box".into(),
        ..Default::default()
    };
    for k in 0..8 {
        d.vertices.insert(
            k,
            Vertex {
                id: k,
                x: if k & 1 == 0 { 2. } else { 6. },
                y: if k & 2 == 0 { -2. } else { 5. },
                z: if k & 4 == 0 { 3. } else { 8. },
            },
        );
    }
    let mut edge_map = BTreeMap::new();
    for (face, row) in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ]
    .into_iter()
    .enumerate()
    {
        let ring = (0..4)
            .map(|i| {
                let (a, b) = (row[i], row[(i + 1) % 4]);
                let ends = pair(a, b);
                let next = 20 + edge_map.len() as i64;
                let id = *edge_map.entry(ends).or_insert_with(|| {
                    d.edges.insert(
                        next,
                        Edge {
                            id: next,
                            v1_id: ends.0,
                            v2_id: ends.1,
                            persistent_id: next as u64 + 100,
                            ..Default::default()
                        },
                    );
                    next
                });
                CoEdge {
                    edge_id: id,
                    orientation: if a < b { 1 } else { -1 },
                }
            })
            .collect();
        let id = 100 + face as i64;
        d.faces.insert(
            id,
            Face {
                id,
                loops: vec![ring],
                persistent_id: id as u64 + 100,
                ..Default::default()
            },
        );
    }
    d
}

#[test]
fn skp_exact_hierarchy_preserves_duplicate_occurrences_raw_f64_and_metre_translation() {
    let mut m = SkpModel::default();
    let mut leaf = Definition {
        id: 20,
        ..Default::default()
    };
    leaf.vertices.insert(
        1,
        Vertex {
            id: 1,
            x: 1e9,
            ..Default::default()
        },
    );
    leaf.vertices.insert(
        2,
        Vertex {
            id: 2,
            x: 1e9 + 1.,
            ..Default::default()
        },
    );
    let mut box_source = source_cube();
    box_source.instances.push(Instance {
        ref_idx: Some(20),
        ..Default::default()
    });
    m.definitions.insert(10, box_source);
    m.definitions.insert(20, leaf);
    m.root_mut().instances = vec![
        Instance {
            id: Some(99),
            ref_idx: Some(10),
            ..Default::default()
        },
        Instance {
            id: Some(100),
            guid: "def-box".into(),
            matrix: vec![1., 0., 0., 0., 1., 0., 0., 0., 1., 1e12 + 0.25, 2., -4., 1.],
            ..Default::default()
        },
    ];
    let out = import_skp_exact_model(&m, &SkpImportOptions::default()).unwrap();
    assert!(out.diagnostics.is_empty());
    assert_eq!(
        out.root
            .instances
            .iter()
            .map(|i| (i.definition, i.source_index))
            .collect::<Vec<_>>(),
        [(10, 0), (10, 1)]
    );
    assert_eq!(
        out.root.instances[1].matrix_z_up_m.unwrap()[9],
        (1e12 + 0.25) * METRES_PER_INCH
    );
    assert_eq!(out.definitions[&10].instances[0].definition, 20);
    let a = out.definitions[&20].vertices_m[&1][0];
    let b = out.definitions[&20].vertices_m[&2][0];
    assert_ne!(a, b);
    assert_eq!(a as f32, b as f32);
}

#[test]
fn skp_exact_filters_bad_geometry_and_cycles_with_typed_diagnostics() {
    let mut d = source_cube();
    d.vertices.get_mut(&0).unwrap().x = f64::NAN;
    d.instances.push(Instance {
        ref_idx: Some(10),
        ..Default::default()
    });
    d.instances.push(Instance {
        ref_idx: Some(777),
        ..Default::default()
    });
    d.instances.push(Instance {
        ref_idx: Some(10),
        matrix: vec![1.],
        ..Default::default()
    });
    let mut m = SkpModel::default();
    m.definitions.insert(10, d);
    let out = import_skp_exact_model(&m, &SkpImportOptions::default()).unwrap();
    for expected in [
        SkpExactIssue::NonFiniteVertex,
        SkpExactIssue::MissingEdgeVertex,
        SkpExactIssue::MissingFaceEdge,
        SkpExactIssue::MissingDefinition,
        SkpExactIssue::InvalidTransform,
        SkpExactIssue::InstanceCycle,
    ] {
        assert!(
            out.diagnostics
                .iter()
                .any(|r| r.definition == Some(10) && r.issue == expected),
            "{expected:?}"
        );
    }
    assert!(!out.definitions[&10].complete_source_geometry);
    assert!(out.definitions[&10].instances.is_empty());
    assert_eq!(out.definitions[&10].faces.len(), 3);
}

#[test]
fn skp_exact_box_uses_only_verified_quad_source_ownership() {
    let mut m = SkpModel::default();
    m.definitions.insert(10, source_cube());
    let out = import_skp_exact_model(&m, &SkpImportOptions::default()).unwrap();
    let box_source = &out.definitions[&10];
    let promoted =
        promote_skp_exact_box(box_source, BodyId("SKP definition 10".into()), 1e-9).unwrap();
    assert_eq!(
        (
            promoted.vertices.len(),
            promoted.edges.len(),
            promoted.faces.len()
        ),
        (8, 12, 6)
    );
    assert_eq!(promoted.body.coedges.len(), 24);
    let mass = tomo_nurbs::brep::v2::measure::measure(&promoted.body).unwrap();
    assert!((mass.volume - 4. * 7. * 5. * METRES_PER_INCH.powi(3)).abs() < 1e-15);
    let mut open = box_source.clone();
    open.faces.remove(&100);
    assert!(promote_skp_exact_box(&open, BodyId("open".into()), 1e-9).is_err());
    let mut reversed = box_source.clone();
    let ring = &mut reversed.faces.get_mut(&100).unwrap().loops[0];
    ring.reverse();
    for edge in ring {
        edge.forward = !edge.forward;
    }
    assert!(matches!(
        promote_skp_exact_box(&reversed, BodyId("wrong sense".into()), 1e-9),
        Err(SkpBoxPromotionError::Unsupported(
            "face directions are not consistently outward"
        ))
    ));
    let mut curve = box_source.clone();
    curve.edges.get_mut(&20).unwrap().curve_id = Some(55);
    assert!(promote_skp_exact_box(&curve, BodyId("curve marker".into()), 1e-9).is_err());
}

#[test]
fn skp_exact_real_vff_mesh_faces_are_never_promoted_as_a_box() {
    let mesh = super::super::SkpMeshOut {
        id: "triangle".into(),
        name: "triangle".into(),
        layer: String::new(),
        color: [10, 20, 30],
        opacity: 1.,
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        normals: vec![],
        indices: vec![0, 1, 2],
        edges: vec![],
    };
    let bytes = super::super::export_skp_bytes(&[mesh], &[], &[], &Default::default()).unwrap();
    let doc = import_skp_exact_bytes(&bytes, &SkpImportOptions::default()).unwrap();
    assert_eq!(
        doc.root.faces.len()
            + doc
                .definitions
                .values()
                .map(|d| d.faces.len())
                .sum::<usize>(),
        1
    );
    for d in std::iter::once(&doc.root).chain(doc.definitions.values()) {
        assert!(promote_skp_exact_box(d, BodyId("no mesh promotion".into()), 1e-9).is_err());
    }
}

#[test]
fn skp_exact_real_vff_component_keeps_shared_quads_and_promotes_definition_only() {
    use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
    use openskp::create_vff::{VffCreateOptions, create_vff};

    let mut writer = create_vff(VffCreateOptions::default()).unwrap();
    let mut component = writer
        .add_component_definition("one closed box", &DefinitionOptions::default())
        .unwrap();
    let cube = source_cube();
    for face in cube.faces.values() {
        let points = face.loops[0]
            .iter()
            .map(|edge| {
                let e = &cube.edges[&edge.edge_id];
                let p = &cube.vertices[&if edge.orientation == 1 {
                    e.v1_id
                } else {
                    e.v2_id
                }];
                [p.x, p.y, p.z]
            })
            .collect::<Vec<_>>();
        component
            .add_face(&points, &FaceOptions::default())
            .unwrap();
    }
    let handle = component.close().unwrap();
    for x in [0., 1e12 + 0.25] {
        writer
            .add_instance(
                &handle,
                &InstanceOptions {
                    translation: [x, 0., 0.],
                    ..Default::default()
                },
            )
            .unwrap();
    }
    let bytes = writer.to_bytes().unwrap();
    let doc = import_skp_exact_bytes(&bytes, &SkpImportOptions::default()).unwrap();
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    assert_eq!(doc.root.instances.len(), 2);
    let key = doc.root.instances[0].definition;
    assert_eq!(doc.root.instances[1].definition, key);
    assert_eq!(
        doc.root.instances[1].matrix_z_up_m.unwrap()[9],
        (1e12 + 0.25) * METRES_PER_INCH
    );
    let box_def = &doc.definitions[&key];
    let solid = promote_skp_exact_box(box_def, BodyId("source VFF box".into()), 1e-9).unwrap();
    assert_eq!(
        (solid.vertices.len(), solid.edges.len(), solid.faces.len()),
        (8, 12, 6)
    );
    assert!(promote_skp_exact_box(&doc.root, BodyId("root has instances".into()), 1e-9).is_err());
}

#[test]
fn skp_exact_real_vff_keeps_rotation_reflection_and_scale_without_baking() {
    use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
    use openskp::create_vff::{VffCreateOptions, create_vff};
    let mut writer = create_vff(VffCreateOptions::default()).unwrap();
    let mut component = writer
        .add_component_definition("transform definition", &DefinitionOptions::default())
        .unwrap();
    let cube = source_cube();
    for face in cube.faces.values() {
        let points = face.loops[0]
            .iter()
            .map(|c| {
                let e = &cube.edges[&c.edge_id];
                let p = &cube.vertices[&if c.orientation == 1 { e.v1_id } else { e.v2_id }];
                [p.x, p.y, p.z]
            })
            .collect::<Vec<_>>();
        component
            .add_face(&points, &FaceOptions::default())
            .unwrap();
    }
    let handle = component.close().unwrap();
    let rotations = [
        [0., -1., 0., 1., 0., 0., 0., 0., 1.],
        [-1., 0., 0., 0., 1., 0., 0., 0., 1.],
        [-2., 0., 0., 0., 1., 0., 0., 0., 1.],
    ];
    for r in rotations {
        writer
            .add_instance(
                &handle,
                &InstanceOptions {
                    matrix3x3: Some(r),
                    ..Default::default()
                },
            )
            .unwrap();
    }
    let doc =
        import_skp_exact_bytes(&writer.to_bytes().unwrap(), &SkpImportOptions::default()).unwrap();
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let [quarter, mirror, scaled] = doc.root.instances.as_slice() else {
        panic!("three occurrences")
    };
    for (p, r) in [quarter, mirror, scaled].into_iter().zip(rotations) {
        assert_eq!(p.matrix_z_up_in.unwrap()[..9], r);
        assert_eq!(p.matrix_z_up_m.unwrap()[..9], r);
        assert_eq!(p.definition, quarter.definition);
    }
    let local = promote_skp_exact_box(
        &doc.definitions[&quarter.definition],
        BodyId("same body".into()),
        1e-9,
    )
    .unwrap();
    let placed = doc
        .promote_box_occurrence(quarter, BodyId("same body".into()), 1e-9)
        .unwrap();
    assert_eq!(local.body.vertices, placed.body.vertices);
    assert_eq!(local.body.edges, placed.body.edges);
    assert_eq!(placed.body.placement.frame().x_axis, Vec3::unit_y());
    assert_eq!(placed.body.placement.frame().y_axis, Vec3::unit_x() * -1.);
    assert!(matches!(
        doc.promote_box_occurrence(mirror, BodyId("reflection".into()), 1e-9),
        Err(SkpOccurrencePromotionError::Reflection)
    ));
    assert!(matches!(
        doc.promote_box_occurrence(scaled, BodyId("scale".into()), 1e-9),
        Err(SkpOccurrencePromotionError::UnsupportedLinearTransform)
    ));
    let mut with_scale = quarter.clone();
    let mut m = with_scale.matrix_z_up_m.unwrap();
    m[12] = -1.;
    with_scale.matrix_z_up_m = Some(m);
    assert!(matches!(
        with_scale.proper_cardinal_placement(),
        Err(SkpOccurrencePromotionError::HomogeneousScale)
    ));
    m[12] = 1.;
    m[9] = 1e12;
    with_scale.matrix_z_up_m = Some(m);
    assert!(matches!(
        doc.promote_box_occurrence(&with_scale, BodyId("survey residual".into()), 1e-9),
        Err(SkpOccurrencePromotionError::TranslationPrecision)
    ));
}

#[test]
fn skp_exact_real_vff_preserves_distinct_large_source_coordinates_that_alias_in_f32() {
    use openskp::create::PolylineOptions;
    use openskp::create_vff::{VffCreateOptions, create_vff};
    let mut builder = create_vff(VffCreateOptions::default()).unwrap();
    builder
        .add_polyline(
            &[[1e9, 0., 0.], [1e9 + 1., 0., 0.]],
            &PolylineOptions::default(),
        )
        .unwrap();
    let doc =
        import_skp_exact_bytes(&builder.to_bytes().unwrap(), &SkpImportOptions::default()).unwrap();
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let v = doc
        .root
        .vertices_m
        .values()
        .map(|p| p[0])
        .collect::<Vec<_>>();
    assert_eq!(v.len(), 2);
    assert_ne!(v[0], v[1]);
    assert_eq!(v[0] as f32, v[1] as f32);
    assert!(doc.root.vertices_in.values().any(|p| p[0] == 1e9 + 1.));
}

#[test]
fn skp_exact_real_vff_convex_planar_prism_uses_authored_faces_and_edge_twins() {
    use openskp::create::FaceOptions;
    use openskp::create_vff::{VffCreateOptions, create_vff};
    let verts = [
        [0., 0., 0.],
        [4., 0., 0.],
        [0., 3., 0.],
        [0., 0., 2.],
        [4., 0., 2.],
        [0., 3., 2.],
    ];
    let faces: [&[usize]; 5] = [
        &[0, 2, 1],
        &[3, 4, 5],
        &[0, 1, 4, 3],
        &[1, 2, 5, 4],
        &[2, 0, 3, 5],
    ];
    let mut builder = create_vff(VffCreateOptions::default()).unwrap();
    for face in faces {
        builder
            .add_face(
                &face.iter().map(|&k| verts[k]).collect::<Vec<_>>(),
                &FaceOptions::default(),
            )
            .unwrap();
    }
    let doc =
        import_skp_exact_bytes(&builder.to_bytes().unwrap(), &SkpImportOptions::default()).unwrap();
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let def = &doc.root;
    let poly =
        promote_skp_exact_convex_planar(def, BodyId("true 3-4-5 prism".into()), 1e-9).unwrap();
    assert_eq!(
        (
            poly.vertices.len(),
            poly.edges.len(),
            poly.faces.len(),
            poly.body.coedges.len()
        ),
        (6, 9, 5, 18)
    );
    assert!(poly.body.coedges.iter().all(|c| c.twin.is_some()));
    assert!(
        poly.body
            .faces
            .iter()
            .all(|f| matches!(f.surface, tomo_nurbs::brep::v2::Surface3D::Plane { .. }))
    );
    let mass = tomo_nurbs::brep::v2::measure::measure(&poly.body).unwrap();
    assert!((mass.volume - 12. * METRES_PER_INCH.powi(3)).abs() < 1e-15);
    let mut bad = def.clone();
    let key = *bad.faces.keys().next().unwrap();
    bad.faces.remove(&key);
    assert!(matches!(
        promote_skp_exact_convex_planar(&bad, BodyId("open".into()), 1e-9),
        Err(SkpConvexPromotionError::Unsupported(_))
    ));
    let mut flipped = def.clone();
    let ring = &mut flipped.faces.get_mut(&key).unwrap().loops[0];
    ring.reverse();
    for c in ring {
        c.forward = !c.forward;
    }
    assert!(matches!(
        promote_skp_exact_convex_planar(&flipped, BodyId("reverse".into()), 1e-9),
        Err(SkpConvexPromotionError::Unsupported(
            "not a unique outward strictly convex source support"
        ))
    ));
    let mut off_lattice = def.clone();
    let k = *off_lattice.vertices_in.keys().next().unwrap();
    off_lattice.vertices_in.get_mut(&k).unwrap()[0] += 0.0001;
    off_lattice.vertices_m.get_mut(&k).unwrap()[0] =
        off_lattice.vertices_in[&k][0] * METRES_PER_INCH;
    assert!(matches!(
        promote_skp_exact_convex_planar(&off_lattice, BodyId("off lattice".into()), 1e-9),
        Err(SkpConvexPromotionError::Unsupported(
            "source coordinates do not lie on the bounded exact 1/4096-inch lattice"
        ))
    ));
}
