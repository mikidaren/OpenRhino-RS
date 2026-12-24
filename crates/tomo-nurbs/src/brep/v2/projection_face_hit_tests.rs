use super::*;
use crate::brep::v2::{
    command::KernelCommandV2,
    primitives::{create_box, create_cylinder},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    RigidPlacement,
};

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn placement(x: f64, z: f64) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: p(x, 0., z),
        ..Plane::xy()
    })
    .unwrap()
}
fn cube(id: &str, z: f64) -> BrepBodyV2 {
    create_box(BodyId(id.into()), placement(0., z), 2., 2., 2.).unwrap()
}
fn scene(bodies: &[BrepBodyV2]) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("live").unwrap();
    s.execute(KernelCommandV2::ImportBrepBatch {
        archives: bodies
            .iter()
            .map(|b| serde_json::to_string(b).unwrap())
            .collect(),
    })
    .unwrap();
    s
}
fn cast(s: &KernelSessionV2, near: Vec3, far: Vec3) -> FaceQueryResult {
    query_cardinal_face_hit(
        s,
        "live",
        s.revision(),
        ProjectionView::Top,
        near,
        far,
        FaceQueryDisplay::OpaqueShaded,
    )
}
fn at(s: &KernelSessionV2, x: f64, y: f64) -> FaceQueryResult {
    cast(s, p(x, y, 20.), p(x, y, -20.))
}
fn hit(r: FaceQueryResult) -> FaceHitV2 {
    if let FaceQueryResult::Hit(h) = r {
        h
    } else {
        panic!("expected hit, got {r:?}")
    }
}
fn top_face(b: &BrepBodyV2) -> FaceId {
    b.faces.iter().find(|f|matches!(f.surface,Surface3D::Plane{frame} if frame.origin.z==2. && frame.normal.z.abs()==1.)).unwrap().id.clone()
}
#[test]
fn same_local_ids_choose_true_front_face_without_writes_or_id_tiebreak() {
    let a = cube("a", 0.);
    let z = cube("z", 6.);
    assert_eq!(top_face(&a), top_face(&z));
    for v in [vec![a.clone(), z.clone()], vec![z.clone(), a.clone()]] {
        let s = scene(&v);
        let before = s.export_checkpoint_json().unwrap();
        let h = hit(at(&s, 1., 1.));
        assert_eq!(
            (h.entity_id, h.body, h.face, h.object_id),
            (EntityIdV2("z".into()), z.id.clone(), top_face(&z), None)
        );
        assert_eq!(s.history_depths(), (1, 0));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    assert_eq!(
        at(&scene(&[cube("z", 0.), cube("a", 0.)]), 1., 1.),
        FaceQueryResult::Ambiguous
    );
}
#[test]
fn holes_pass_to_back_but_actual_rim_and_edge_on_side_refuse() {
    let ring = |points: [[f64; 2]; 4]| {
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: points[i],
                end: points[(i + 1) % 4],
            })
            .collect()
    };
    let sheet = create_planar_srf(
        BodyId("sheet".into()),
        &PlanarProfile {
            frame: Plane {
                origin: p(0., 0., 6.),
                ..Plane::xy()
            },
            outer: ring([[0., 0.], [3., 0.], [3., 3.], [0., 3.]]),
            holes: vec![ring([[0.5, 0.5], [0.5, 1.5], [1.5, 1.5], [1.5, 0.5]])],
        },
        1e-9,
    )
    .unwrap();
    let s = scene(&[sheet, cube("under", 0.)]);
    assert_eq!(hit(at(&s, 1., 1.)).body.0, "under");
    assert_eq!(hit(at(&s, 0.25, 1.)).body.0, "sheet");
    assert_eq!(at(&s, 0.5, 1.), FaceQueryResult::Ambiguous);
    let mut vertical = create_planar_srf(
        BodyId("vertical".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: ring([[0., 0.], [4., 0.], [4., 4.], [0., 4.]]),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap();
    vertical.placement = RigidPlacement::try_from(Plane {
        origin: p(0., 1., 3.),
        x_axis: p(1., 0., 0.),
        y_axis: p(0., 0., 1.),
        normal: p(0., -1., 0.),
    })
    .unwrap();
    let s = scene(&[vertical, cube("under", 0.)]);
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::Ambiguous);
    assert_eq!(hit(at(&s, 1., 0.75)).body.0, "under");
}
#[test]
fn bounded_segment_stale_namespace_revision_clipping_and_near_inside() {
    let s = scene(&[cube("back", 0.), cube("front", 6.)]);
    let b = s.export_checkpoint_json().unwrap();
    assert_eq!(
        cast(&s, p(1., 1., 12.), p(1., 1., 9.)),
        FaceQueryResult::Miss
    );
    assert_eq!(hit(cast(&s, p(1., 1., 5.), p(1., 1., -5.))).body.0, "back");
    assert_eq!(
        cast(&s, p(1., 1., 1.), p(1., 1., -5.)),
        FaceQueryResult::Ambiguous
    );
    for (name, rev) in [("other", s.revision()), ("live", s.revision() + 1)] {
        assert_eq!(
            query_cardinal_face_hit(
                &s,
                name,
                rev,
                ProjectionView::Top,
                p(1., 1., 10.),
                p(1., 1., 0.),
                FaceQueryDisplay::OpaqueShaded
            ),
            FaceQueryResult::Stale
        );
    }
    assert_eq!(
        query_cardinal_face_hit(
            &s,
            "live",
            s.revision(),
            ProjectionView::Top,
            p(1., 1., 10.),
            p(1., 1., 0.),
            FaceQueryDisplay::Clipped
        ),
        FaceQueryResult::Unsupported
    );
    assert_eq!(
        cast(&s, p(1., 1., 10.), p(2., 1., 0.)),
        FaceQueryResult::Unsupported
    );
    assert_eq!(s.export_checkpoint_json().unwrap(), b);
}
fn uid(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
}
fn edit(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    s.execute(KernelCommandV2::DocumentEdit { edit }).unwrap();
}
fn tagged(s: &mut KernelSessionV2) {
    edit(
        s,
        DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(1),
            name: "Model".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }),
    );
    edit(
        s,
        DocumentEditV2::Attach(vec![DocumentObjectV2 {
            id: uid(2),
            name: "Front".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity {
                id: EntityIdV2("front".into()),
            },
        }]),
    );
}
#[test]
fn native_document_visibility_lock_blocks_and_cold_open_is_stale() {
    let mut s = scene(&[cube("back", 0.), cube("front", 6.)]);
    tagged(&mut s);
    assert_eq!(hit(at(&s, 1., 1.)).object_id, Some(uid(2)));
    edit(
        &mut s,
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetLocked {
            target: uid(2),
            locked: true,
        }]),
    );
    let bytes = s.export_checkpoint_json().unwrap();
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::BlockedLocked);
    assert_eq!(bytes, s.export_checkpoint_json().unwrap());
    let cold = KernelSessionV2::import_checkpoint_json("cold", &bytes).unwrap();
    assert_eq!(at(&cold, 1., 1.), FaceQueryResult::Stale);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    edit(
        &mut s,
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetVisibility {
            target: uid(2),
            visible: false,
        }]),
    );
    assert_eq!(hit(at(&s, 1., 1.)).body.0, "back");
}
#[test]
fn unsupported_curved_cover_and_budget_never_turn_into_a_face_hit() {
    let c = create_cylinder(BodyId("analytic".into()), placement(0., 6.), 2., 2.).unwrap();
    let s = scene(&[cube("back", 0.), c]);
    let before = s.export_checkpoint_json().unwrap();
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::Unsupported);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut s = KernelSessionV2::new("live").unwrap();
    for i in 0..=MAX_BODIES {
        s.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&cube(&format!("b{i}"), 0.)).unwrap(),
        })
        .unwrap();
    }
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::BudgetExceeded);
}
#[test]
fn six_signed_orthographic_views_return_six_distinct_native_faces() {
    let b = cube("stock", 0.);
    let s = scene(std::slice::from_ref(&b));
    let before = s.export_checkpoint_json().unwrap();
    let mut ids = std::collections::BTreeSet::new();
    for (v, n) in [
        (ProjectionView::Top, p(0., 0., 1.)),
        (ProjectionView::Bottom, p(0., 0., -1.)),
        (ProjectionView::Right, p(1., 0., 0.)),
        (ProjectionView::Left, p(-1., 0., 0.)),
        (ProjectionView::Front, p(0., -1., 0.)),
        (ProjectionView::Back, p(0., 1., 0.)),
    ] {
        let center = p(1., 1., 1.);
        let h = hit(query_cardinal_face_hit(
            &s,
            "live",
            s.revision(),
            v,
            center + n * 10.,
            center - n * 10.,
            FaceQueryDisplay::OpaqueShaded,
        ));
        let expected = &b
            .faces
            .iter()
            .find(|f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal==n))
            .unwrap()
            .id;
        assert_eq!(&h.face, expected);
        assert!(ids.insert(h.face));
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
#[test]
fn graph_instance_hidden_or_locked_is_not_an_unbound_root_body() {
    let mut s = scene(&[cube("back", 0.), cube("front", 6.)]);
    tagged(&mut s);
    edit(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Define {
            definition: DocumentDefinitionV2 {
                id: uid(3),
                name: "Linked".into(),
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 0,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![uid(2)],
            },
            model_objects: vec![uid(2)],
        }),
    );
    assert_eq!(hit(at(&s, 1., 1.)).body.0, "back");
    let m = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    edit(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Insert {
            instance: DocumentInstanceV2 {
                id: uid(4),
                name: "Instance".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: uid(3),
                layer: uid(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: m,
                metre_transform: m,
            },
        }),
    );
    let b = s.export_checkpoint_json().unwrap();
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::Unsupported);
    assert_eq!(s.export_checkpoint_json().unwrap(), b);
    edit(
        &mut s,
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetLocked {
            target: uid(4),
            locked: true,
        }]),
    );
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::Unsupported);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    edit(
        &mut s,
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetVisibility {
            target: uid(4),
            visible: false,
        }]),
    );
    assert_eq!(hit(at(&s, 1., 1.)).body.0, "back");
}

#[test]
fn no_false_positive_from_inherited_layer_lock_transparency_or_incomplete_inventory() {
    let mut s = scene(&[cube("back", 0.), cube("front", 6.)]);
    tagged(&mut s);
    let mut child = s.document_graph().unwrap().layers[0].clone();
    child.id = uid(5);
    child.name = "Child".into();
    child.parent = Some(uid(1));
    edit(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create { layer: child }]),
    );
    edit(
        &mut s,
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::ChangeLayer {
            target: uid(2),
            layer: uid(5),
        }]),
    );
    edit(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked {
            id: uid(1),
            locked: true,
        }]),
    );
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::BlockedLocked);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    edit(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetVisibility {
            id: uid(1),
            visible: false,
        }]),
    );
    assert_eq!(hit(at(&s, 1., 1.)).body.0, "back");
    s.execute(KernelCommandV2::Undo {}).unwrap();
    edit(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetAppearance {
            id: uid(5),
            color: [0, 0, 0, 63],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            expanded: true,
        }]),
    );
    assert_eq!(at(&s, 1., 1.), FaceQueryResult::Unsupported);
    let mut graph = s.document_graph().unwrap().clone();
    graph
        .layers
        .iter_mut()
        .find(|r| r.id == uid(5))
        .unwrap()
        .color[3] = 0;
    graph.source_omissions.push(DocumentSourceOmissionV2 {
        type_code: 5,
        byte_length: 12,
    });
    let mut imported = KernelSessionV2::new("live").unwrap();
    imported
        .import_document_atomic_at(
            0,
            graph,
            vec![KernelEntityV2::Body {
                body: cube("front", 6.),
            }],
        )
        .unwrap();
    let b = imported.export_checkpoint_json().unwrap();
    assert_eq!(at(&imported, 1., 1.), FaceQueryResult::Unsupported);
    assert_eq!(b, imported.export_checkpoint_json().unwrap());
}
