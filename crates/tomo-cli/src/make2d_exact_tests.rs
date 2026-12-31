use super::*;
use tomo_nurbs::brep::v2::{
    primitives::{create_box, create_cylinder},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    RigidPlacement,
};

fn pose(origin: Vec3) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .unwrap()
}
fn box_body(id: &str, origin: Vec3) -> BrepBodyV2 {
    create_box(BodyId(id.into()), pose(origin), 4., 3., 2.).unwrap()
}
fn shell_profile(
    id: &str,
    z: f64,
    (x0, x1, y0, y1): (f64, f64, f64, f64),
    holes: &[(f64, f64, f64, f64)],
) -> BrepBodyV2 {
    let ring = |x0, x1, y0, y1| {
        let p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        (0..p.len())
            .map(|i| ProfileSegment::Line {
                start: p[i],
                end: p[(i + 1) % p.len()],
            })
            .collect()
    };
    create_planar_srf(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., z),
                ..Plane::xy()
            },
            outer: ring(x0, x1, y0, y1),
            holes: holes
                .iter()
                .map(|&(x0, x1, y0, y1)| ring(x0, x1, y0, y1))
                .collect(),
        },
        TOL,
    )
    .unwrap()
}
fn req(body: &BrepBodyV2, role: SemanticRole) -> SemanticRequest {
    SemanticRequest {
        role,
        body: body.id.clone(),
        face: None,
        inner_loop: None,
        expect_count: None,
    }
}
fn seeded(bodies: Vec<BrepBodyV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("bonus-exact-golden").unwrap();
    s.import_entities_atomic_at(
        0,
        bodies
            .into_iter()
            .map(|body| KernelEntityV2::Body { body })
            .collect(),
    )
    .unwrap();
    s
}
fn words(s: &[&str]) -> Vec<String> {
    s.iter().map(|s| s.to_string()).collect()
}

#[test]
fn make2d_exact_selectors_use_world_geometry_and_stable_qualified_handles() {
    let cube = box_body("selected", Vec3::new(10., -5., 7.));
    let top = resolve_semantic_selection(&cube, &req(&cube, SemanticRole::Top)).unwrap();
    let bottom = resolve_semantic_selection(&cube, &req(&cube, SemanticRole::Bottom)).unwrap();
    assert_eq!((top.objects.len(), bottom.objects.len()), (1, 1));
    assert_ne!(top.objects, bottom.objects);
    assert_eq!(top.drawing_edges.len(), 4);
    let depth = |s: &SemanticSelection| {
        let TopologyId::Face(id) = &s.objects[0].entity else {
            panic!("qualified face required")
        };
        let f = cube.faces.iter().find(|f| f.id == *id).unwrap();
        let Surface3D::Plane { frame } = f.surface else {
            panic!("planar box")
        };
        // Support coordinates are body-local; lift a point without using the selector's projection.
        let p = frame.origin;
        let placement = cube.placement.frame();
        placement.origin.z
            + placement.x_axis.z * p.x
            + placement.y_axis.z * p.y
            + placement.normal.z * p.z
    };
    assert_eq!((depth(&top), depth(&bottom)), (9., 7.));
    let mut vert = req(&cube, SemanticRole::Vertical);
    assert_eq!(
        resolve_semantic_selection(&cube, &vert).unwrap_err().kind,
        ExactFailure::Ambiguity
    );
    vert.expect_count = Some(3);
    assert_eq!(
        resolve_semantic_selection(&cube, &vert).unwrap_err().kind,
        ExactFailure::Ambiguity
    );
    vert.expect_count = Some(4);
    let listed = resolve_semantic_selection(&cube, &vert).unwrap();
    assert_eq!(listed.objects.len(), 4);
    assert!(listed.objects.iter().all(|o| o.body == cube.id));
    assert!(listed.drawing_edges.windows(2).all(|w| w[0] < w[1]));
    let mut permuted = cube.clone();
    permuted.faces.reverse();
    permuted.edges.reverse();
    permuted.vertices.reverse();
    permuted.coedges.reverse();
    permuted.loops.reverse();
    assert_eq!(
        resolve_semantic_selection(&permuted, &vert).unwrap(),
        listed
    );
    let second = box_body("same local IDs, different body", Vec3::zero());
    assert!(second.edges.iter().any(|e| e.id == listed.drawing_edges[0]));
    assert_eq!(
        resolve_semantic_selection(&second, &vert).unwrap_err().kind,
        ExactFailure::Selection
    );
}
#[test]
fn make2d_exact_opening_selection_requires_authored_face_and_concrete_loop() {
    let sheet = shell_profile(
        "two cut-outs",
        2.,
        (0., 8., 0., 8.),
        &[(2., 4., 2., 5.), (5., 6., 2., 5.)],
    );
    let face = &sheet.faces[0];
    let mut inner = req(&sheet, SemanticRole::InteriorOpening);
    assert_eq!(
        resolve_semantic_selection(&sheet, &inner).unwrap_err().kind,
        ExactFailure::Usage
    );
    inner.face = Some(face.id.clone());
    inner.expect_count = Some(4);
    assert_eq!(
        resolve_semantic_selection(&sheet, &inner).unwrap_err().kind,
        ExactFailure::Ambiguity
    );
    inner.inner_loop = face.outer_loop.clone();
    assert_eq!(
        resolve_semantic_selection(&sheet, &inner).unwrap_err().kind,
        ExactFailure::Selection
    );
    inner.inner_loop = Some(face.inner_loops[1].clone());
    let picked = resolve_semantic_selection(&sheet, &inner).unwrap();
    assert_eq!(picked.owning_loop, inner.inner_loop);
    assert_eq!(picked.objects.len(), 4);
    let mut outer = req(&sheet, SemanticRole::OuterRim);
    outer.face = Some(face.id.clone());
    let exterior = resolve_semantic_selection(&sheet, &outer).unwrap();
    assert_eq!(exterior.owning_loop, face.outer_loop);
    assert!(exterior
        .drawing_edges
        .iter()
        .all(|e| !picked.drawing_edges.contains(e)));
    let solid = box_body("unperforated", Vec3::zero());
    let mut absent = req(&solid, SemanticRole::InteriorOpening);
    absent.face = Some(solid.faces[0].id.clone());
    assert_eq!(
        resolve_semantic_selection(&solid, &absent)
            .unwrap_err()
            .kind,
        ExactFailure::Unsupported
    );
    assert_eq!(
        resolve_semantic_selection(&sheet, &req(&sheet, SemanticRole::Top))
            .unwrap_err()
            .kind,
        ExactFailure::Unsupported
    );
}
#[test]
fn make2d_exact_packet_keeps_all_real_occluders_even_with_a_source_scope() {
    let src = shell_profile("trace", 0., (-4., 12., 3., 4.), &[]);
    let panel = shell_profile(
        "front with real void",
        2.,
        (0., 8., 0., 8.),
        &[(2., 4., 2., 5.)],
    );
    let session = seeded(vec![src.clone(), panel.clone()]);
    let mut rim = req(&src, SemanticRole::OuterRim);
    rim.face = Some(src.faces[0].id.clone());
    let options = ExactMake2dOptions {
        view: ExactView::Top,
        body: Some(src.id.clone()),
        selection: Some(rim),
        ..Default::default()
    };
    let packet = build_exact_packet(&session, &options).unwrap();
    assert_eq!(packet["schema"], SCHEMA);
    assert_eq!(packet["output_kind"], "exact_curve_packet");
    assert_eq!(packet["chart"]["axis_length_squared"], json!([1., 1., 1.]));
    assert_eq!(
        packet["occluder_bodies"],
        json!(["front with real void", "trace"])
    );
    assert_eq!(packet["edges"].as_array().unwrap().len(), 4);
    let lower = packet["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["curve"]["start"] == json!([-4., 3., 0.]) && e["curve"]["end"] == json!([12., 3., 0.])
        })
        .unwrap();
    assert_eq!(lower["source"]["body_id"], src.id.0);
    assert_eq!(lower["curve"]["kind"], "line");
    let expected = json!([
        {"domain":{"min":0.,"max":0.25},"visibility":"visible","occluders":[]},
        {"domain":{"min":0.25,"max":0.375},"visibility":"hidden","occluders":[{"body_id":panel.id,"face_id":panel.faces[0].id}]},
        {"domain":{"min":0.375,"max":0.5},"visibility":"visible","occluders":[]},
        {"domain":{"min":0.5,"max":0.75},"visibility":"hidden","occluders":[{"body_id":panel.id,"face_id":panel.faces[0].id}]},
        {"domain":{"min":0.75,"max":1.},"visibility":"visible","occluders":[]}
    ]);
    assert_eq!(lower["spans"], expected);
    let cold = KernelSessionV2::import_checkpoint_json(
        "cold-make2d",
        &session.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_vec(&build_exact_packet(&cold, &options).unwrap()).unwrap(),
        serde_json::to_vec(&packet).unwrap()
    );
    let reordered = seeded(vec![panel, src]);
    assert_eq!(build_exact_packet(&reordered, &options).unwrap(), packet);
}
#[test]
fn make2d_exact_mixed_occluders_and_dangerously_broad_invocations_refuse_atomically() {
    let sheet = shell_profile("selected target", 0., (-4., 12., 3., 4.), &[]);
    let column = create_cylinder(
        BodyId("side-view occluding column".into()),
        RigidPlacement::try_from(Plane::xz()).unwrap(),
        1.,
        2.,
    )
    .unwrap();
    let scene = seeded(vec![sheet.clone(), column]);
    let options = ExactMake2dOptions {
        view: ExactView::Top,
        body: Some(sheet.id),
        selection: None,
        ..Default::default()
    };
    let error = build_exact_packet(&scene, &options).unwrap_err();
    assert_eq!(error.kind, ExactFailure::Unsupported);
    assert!(error.detail.contains("complete scene"));
    for arg in [
        words(&["source.json", "--select", "vertical"]),
        words(&["source.json", "--out", "drawing.zip"]),
        words(&["source.json", "--isolated-cylinder", "--out", "drawing.dxf"]),
        words(&["source.json", "--body-id", "x", "--body-id", "y"]),
        words(&["source.json", "--body-id", "x", "--select", "outer_rim"]),
        words(&[
            "source.json",
            "--body-id",
            "x",
            "--select",
            "vertical",
            "--expect-count",
            "0",
        ]),
    ] {
        let res = run_make2d_exact(&arg, |_| panic!("invalid options reached the loader"));
        assert!(res.unwrap_err().contains("[usage]"));
    }
    let res = run_make2d_exact(&words(&["path.json", "--view=front", "--json"]), |p| {
        assert_eq!(p, Path::new("path.json"));
        Err("old scene is not an exact checkpoint".into())
    });
    assert_eq!(res.unwrap_err(), "old scene is not an exact checkpoint");
}

#[test]
fn make2d_exact_explicit_isolated_cylinder_emits_true_curves_and_keeps_face_provenance() {
    let c = create_cylinder(BodyId("column".into()), pose(Vec3::zero()), 1., 2.).unwrap();
    let scene = seeded(vec![c.clone()]);
    let o = ExactMake2dOptions {
        isolated_cylinder: true,
        ..Default::default()
    };
    let top = build_exact_packet(&scene, &o).unwrap();
    assert_eq!(top["profile"], "isolated_cylinder");
    assert_eq!(
        (top["visible_spans"].as_u64(), top["hidden_spans"].as_u64()),
        (Some(1), Some(1))
    );
    let strokes = top["strokes"].as_array().unwrap();
    assert_eq!(strokes.len(), 2);
    for stroke in strokes {
        assert_eq!(stroke["curve"]["kind"], "circle");
        assert_eq!(stroke["source"]["kind"], "rim");
        assert!(c
            .edges
            .iter()
            .any(|e| stroke["source"]["edge_id"] == e.id.0));
        assert!(stroke["coincident_opposite"].is_object());
    }
    let front = build_exact_packet(
        &scene,
        &ExactMake2dOptions {
            view: ExactView::Front,
            ..o.clone()
        },
    )
    .unwrap();
    let front = front["strokes"].as_array().unwrap();
    let wall: Vec<_> = front
        .iter()
        .filter(|s| s["source"]["kind"] == "wall_silhouette")
        .collect();
    assert_eq!(wall.len(), 2);
    for s in wall {
        assert_eq!(s["curve"]["kind"], "line");
        assert!(
            s["source"].get("edge_id").is_none(),
            "do not assign a persisted edge ID to a true silhouette"
        );
    }
    let other = seeded(vec![
        c,
        box_body("actual extra occluding body", Vec3::zero()),
    ]);
    assert_eq!(
        build_exact_packet(&other, &o).unwrap_err().kind,
        ExactFailure::Unsupported
    );
    let a = words(&["path.json", "--isolated-cylinder", "--body-id", "x"]);
    assert!(run_make2d_exact(&a, |_| panic!(
        "isolated scene may not reach loader with selection"
    ))
    .is_err());
}

#[test]
fn make2d_exact_native_files_preserve_real_opening_and_never_clobber() {
    use std::fs;
    use tomo_cad::exact_curves::{read_exact_dxf_document, ExactDxfUnitPolicy};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let scratch =
        Scratch(std::env::temp_dir().join(format!("tomo-native-make2d-{}", uuid::Uuid::new_v4())));
    fs::create_dir(&scratch.0).unwrap();

    let trace = shell_profile("trace", 0., (-4., 12., 3., 4.), &[]);
    let panel = shell_profile("panel", 2., (0., 8., 0., 8.), &[(2., 4., 2., 5.)]);
    let checkpoint = scratch.0.join("drawing.checkpoint.json");
    let archive = seeded(vec![trace.clone(), panel])
        .export_checkpoint_json()
        .unwrap();
    fs::write(&checkpoint, &archive).unwrap();
    let load = crate::exact_io::load_checkpoint;
    let args = |input: &Path, output: &Path| {
        words(&[
            input.to_str().unwrap(),
            "--view",
            "top",
            "--body-id",
            "trace",
            "--out",
            output.to_str().unwrap(),
        ])
    };

    let output_svg = scratch.0.join("new.svg");
    let svg_receipt = run_make2d_exact(&args(&checkpoint, &output_svg), load).unwrap();
    let svg = fs::read_to_string(&output_svg).unwrap();
    assert_eq!(svg_receipt["schema"], NATIVE_SCHEMA);
    assert_eq!(svg_receipt["format"], "svg");
    assert_eq!(svg_receipt["bytes"].as_u64(), Some(svg.len() as u64));
    assert!(!svg.contains("<image") && !svg.contains("<polyline"));
    let svg_spans = |layer: &str| -> Vec<(f64, f64)> {
        let group = svg
            .split_once(&format!(r#"<g id="{layer}""#))
            .unwrap()
            .1
            .split_once("</g>")
            .unwrap()
            .0;
        group
            .lines()
            .filter(|r| r.starts_with("<line "))
            .filter_map(|r| {
                let field = |name: &str| -> f64 {
                    r.split_once(&format!("{name}=\""))
                        .unwrap()
                        .1
                        .split_once('"')
                        .unwrap()
                        .0
                        .parse()
                        .unwrap()
                };
                (field("y1") == 3. && field("y2") == 3.).then(|| (field("x1"), field("x2")))
            })
            .collect()
    };
    let visible = [(-4., 0.), (2., 4.), (8., 12.)];
    let hidden = [(0., 2.), (4., 8.)];
    assert_eq!(svg_spans("Make2D_Visible"), visible);
    assert_eq!(svg_spans("Make2D_Hidden"), hidden);

    let output_dxf = scratch.0.join("new.dxf");
    let dxf_receipt = run_make2d_exact(&args(&checkpoint, &output_dxf), load).unwrap();
    let dxf = fs::read_to_string(&output_dxf).unwrap();
    assert_eq!(dxf_receipt["schema"], NATIVE_SCHEMA);
    assert_eq!(dxf_receipt["format"], "dxf");
    assert_eq!(dxf_receipt["bytes"].as_u64(), Some(dxf.len() as u64));
    let imported = read_exact_dxf_document(&dxf, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(imported.resolved_units, CadUnits::Meters);
    // The curve-only adapter inventories native LINE rather than raising it
    // to a curved DTO. The group checks below verify each line's endpoints.
    assert!(imported.curves.is_empty());
    assert_eq!(imported.other_entity_counts, [("LINE".into(), 12)].into());
    let dxf_spans = |layer: &str| -> Vec<(f64, f64)> {
        dxf.split("0\nLINE\n")
            .skip(1)
            .filter_map(|r| {
                let fields: Vec<_> = r.lines().collect();
                let field = |code: &str| -> &str {
                    fields.chunks_exact(2).find(|p| p[0] == code).unwrap()[1]
                };
                let real = |code| field(code).parse::<f64>().unwrap();
                (field("8") == layer && real("20") == 3. && real("21") == 3.)
                    .then(|| (real("10"), real("11")))
            })
            .collect()
    };
    assert_eq!(dxf_spans("Make2D_Visible"), visible);
    assert_eq!(dxf_spans("Make2D_Hidden"), hidden);

    for (output, bytes) in [(&output_svg, svg.as_bytes()), (&output_dxf, dxf.as_bytes())] {
        let err = run_make2d_exact(&args(&checkpoint, output), load).unwrap_err();
        assert!(err.contains("refusing to overwrite"), "{err}");
        assert_eq!(fs::read(output).unwrap(), bytes);
    }

    let bad = scratch.0.join("mixed.checkpoint.json");
    let column = create_cylinder(
        BodyId("column".into()),
        RigidPlacement::try_from(Plane::xz()).unwrap(),
        1.,
        2.,
    )
    .unwrap();
    fs::write(
        &bad,
        seeded(vec![trace, column])
            .export_checkpoint_json()
            .unwrap(),
    )
    .unwrap();
    let not_created = scratch.0.join("unsupported.dxf");
    let error = run_make2d_exact(&args(&bad, &not_created), load).unwrap_err();
    assert!(error.contains("[unsupported_geometry]"), "{error}");
    assert!(!not_created.exists());
    assert_eq!(fs::read(checkpoint).unwrap(), archive.as_bytes());
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 4);
    if let Some(dir) = std::env::var_os("TOMO_CLI_EXACT_DRAWING_WITNESS_DIR") {
        let dir = PathBuf::from(dir);
        fs::write(
            dir.join("bonus-opening.checkpoint.json"),
            archive.as_bytes(),
        )
        .unwrap();
    }
}

fn authored_loose_scene(bodies: &[BrepBodyV2], with_occurrence: bool) -> KernelSessionV2 {
    use tomo_nurbs::brep::v2::session_document::*;
    let uid = |i: usize| DocumentIdV2(format!("00000000-0000-4000-8000-{i:012x}"));
    let layers = (0..bodies.len())
        .map(|i| DocumentLayerV2 {
            id: uid(10 + i),
            name: format!("Construction {}", i + 1),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        })
        .collect();
    let entities: Vec<_> = bodies
        .iter()
        .cloned()
        .map(|body| KernelEntityV2::Body { body })
        .collect();
    let objects: Vec<_> = entities
        .iter()
        .enumerate()
        .map(|(i, e)| DocumentObjectV2 {
            id: uid(30 + i),
            name: format!("Component {}", i + 1),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(10 + i),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
        })
        .collect();
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers,
        materials: vec![],
        groups: vec![DocumentGroupV2 {
            id: uid(60),
            name: "Floor group".into(),
            members: objects.iter().map(|o| o.id.clone()).collect(),
        }],
        definitions: vec![],
        objects,
        instances: vec![],
    };
    // An uninstantiated definition is not physical geometry in model space.
    let mut template = graph.objects[0].clone();
    template.id = uid(61);
    template.owner = DocumentOwnerV2::Definition { id: uid(62) };
    template.mode = DocumentObjectModeV2::DefinitionMember;
    template.geometry = DocumentGeometryV2::DefinitionEntity {
        entity: KernelEntityV2::Body {
            body: box_body("template", Vec3::new(0., 0., 0.)),
        }
        .into(),
    };
    graph.objects.push(template);
    graph.definitions.push(DocumentDefinitionV2 {
        id: uid(62),
        name: "Unused prototype".into(),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![uid(61)],
    });
    if with_occurrence {
        let transform = [
            [1., 0., 0., 8.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        graph.instances.push(DocumentInstanceV2 {
            id: uid(63),
            name: "Placed prototype".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: uid(62),
            layer: uid(10),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform: transform,
            metre_transform: transform,
        });
    }
    let mut session = KernelSessionV2::new("authored-drawing").unwrap();
    session
        .import_document_atomic_at(0, graph, entities)
        .unwrap();
    session
}

#[test]
fn authored_loose_body_scene_preserves_complete_hlr_and_native_vectors_after_cold_open() {
    let bodies = vec![
        box_body("floor", Vec3::new(0., 0., 0.)),
        create_box(
            BodyId("upper".into()),
            pose(Vec3::new(1., 1., 2.5)),
            2., 1., 1.,
        ).unwrap(),
    ];
    let bare = seeded(bodies.clone());
    let authored = authored_loose_scene(&bodies, false);
    let saved = authored.export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("cold-drawing", &saved).unwrap();
    for view in [ExactView::Top, ExactView::Front, ExactView::Right] {
        let opt = ExactMake2dOptions {
            view,
            ..Default::default()
        };
        let expected = build_exact_packet(&bare, &opt).unwrap();
        assert_eq!(build_exact_packet(&cold, &opt).unwrap(), expected);
    }
    assert_eq!(
        batch_front_elevation(&cold).unwrap(),
        batch_front_elevation(&bare).unwrap()
    );
    assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
}

#[test]
fn authored_scene_with_linked_occurrence_is_not_silently_truncated() {
    let bodies = vec![
        box_body("floor", Vec3::zero()),
        box_body("upper", Vec3::new(1., 1., 3.)),
    ];
    let session = authored_loose_scene(&bodies, true);
    let error = build_exact_packet(&session, &Default::default()).unwrap_err();
    assert_eq!(error.kind, ExactFailure::Unsupported);
}
