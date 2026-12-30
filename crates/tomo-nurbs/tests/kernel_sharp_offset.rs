//! Same public Offset command in a displaced decimal and a true tilted CPlane.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
    session::{
        session_document::{
            DocumentEditV2, DocumentGeometryV2, DocumentIdV2, DocumentLayerV2,
            DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
        },
        KernelSessionV2,
    },
    Curve3D,
};

const DECIMAL: &str =
    include_str!("../../../corpus/failures/kernel/offset-sharp-decimal-chart.json");
const TILTED: &str = include_str!("../../../corpus/failures/kernel/offset-sharp-tilted-chart.json");

fn setup(case: &mut Value) -> (KernelSessionV2, Cmd) {
    let mut commands: Vec<Cmd> = serde_json::from_value(case["commands"].take()).unwrap();
    let edit = commands.pop().unwrap();
    let mut s = KernelSessionV2::new("sharp-physical-offset").unwrap();
    for command in commands {
        s.execute(command).unwrap();
    }
    (s, edit)
}

fn bind_rail(s: &mut KernelSessionV2, source: EntityIdV2) {
    let id = |n| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
    let layer = DocumentLayerV2 {
        id: id(1),
        name: "Offset construction".into(),
        parent: None,
        material: None,
        color: [1, 2, 3, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    };
    s.execute(Cmd::DocumentEdit {
        edit: DocumentEditV2::Initialize(layer),
    })
    .unwrap();
    let row = DocumentObjectV2 {
        id: id(2),
        name: "reference plan".into(),
        layer: id(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        geometry: DocumentGeometryV2::SessionEntity { id: source },
    };
    s.execute(Cmd::DocumentEdit {
        edit: DocumentEditV2::Attach(vec![row]),
    })
    .unwrap();
}

#[test]
fn default_sharp_offset_preserves_decimal_and_tilted_line_chain_geometry() {
    let source = EntityIdV2("rail".into());
    let result = EntityIdV2("sharp:1".into());
    for fixture in [DECIMAL, TILTED] {
        let mut case: Value = serde_json::from_str(fixture).unwrap();
        let expected: Vec<Vec3> =
            serde_json::from_value(case["expected_curves"][0]["vertices"].take()).unwrap();
        // The actual command UI omits this field for default Sharp.
        case["commands"][1]["edits"][0]
            .as_object_mut()
            .unwrap()
            .remove("corner");
        let (mut s, edit) = setup(&mut case);
        bind_rail(&mut s, source.clone());
        let graph = s.document_graph().unwrap().clone();
        let authored = s.entity(&source).unwrap().clone();
        let before = s.export_checkpoint_json().unwrap();
        let base = s.revision();
        let KernelOutputV2::Preview { lease, change } = s
            .execute(Cmd::Preview {
                owner: "sharp-physical-offset".into(),
                base_revision: base,
                edit: Box::new(edit),
            })
            .unwrap()
            .output
        else {
            panic!("native sharp preview")
        };
        assert_eq!(change.upserted, vec![result.clone()]);
        assert!(change.removed.is_empty());
        assert_eq!(change.document_upserted.len(), 1);
        assert_eq!(s.document_graph(), Some(&graph));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        }) = s.preview_entity(&lease, &result).unwrap()
        else {
            panic!("native linear polyline expected")
        };
        assert_eq!(curve.degree, 1);
        assert!(!curve.closed);
        assert_eq!(curve.control_points.len(), 3);
        for (pole, vertex) in curve.control_points.iter().zip(&expected) {
            assert!(
                pole.pos.distance(*vertex) <= 1e-9,
                "{:?} != {vertex:?}",
                pole.pos
            );
        }
        let exact = curve.clone();
        let original = s.entity(&source).unwrap();
        assert_eq!(original, &authored);
        assert_eq!(
            s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
            base + 1
        );
        assert_eq!(s.entity(&source).unwrap(), &authored);
        let modeled = s.document_graph().unwrap().clone();
        assert_eq!(modeled.objects.len(), 2);
        assert_eq!(modeled.objects[0], graph.objects[0]);
        let output = &modeled.objects[1];
        assert_eq!(output.layer, graph.objects[0].layer);
        assert_eq!(output.name, graph.objects[0].name);
        assert_eq!(output.material_source, graph.objects[0].material_source);
        assert_eq!(
            output.geometry,
            DocumentGeometryV2::SessionEntity { id: result.clone() }
        );
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "sharp-offset-cold",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&graph));
        assert_eq!(cold.entity(&source).unwrap(), &authored);
        assert!(cold.entity(&result).is_none());
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&modeled));
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        }) = cold.entity(&result)
        else {
            panic!("redo native polyline")
        };
        assert_eq!(curve, &exact);
    }
}

#[test]
fn sharp_offset_does_not_project_a_genuinely_nonparallel_source_into_the_plane() {
    let mut case: Value = serde_json::from_str(TILTED).unwrap();
    let cp = &mut case["commands"][0]["controls"][2];
    cp[0] = json!(cp[0].as_f64().unwrap() + 8e-6);
    cp[1] = json!(cp[1].as_f64().unwrap() - 6e-6);
    let (mut s, edit) = setup(&mut case);
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(edit).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn cold_round_and_cap_archives_keep_pre_source_chart_geometry() {
    // Exported by the actual pre-P4 kernel after two bound CurveEdit
    // transactions. Both old recipes placed their result at CPlane z=0,
    // while the stored input rail's real elevation is z=5e-10.
    let old = include_str!("../src/brep/v2/fixtures/legacy-bound-round-cap-offset.json");
    let mut s = KernelSessionV2::import_checkpoint_json("legacy-offset-replay", old).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), old.trim_end());
    assert_eq!(s.revision(), 5);
    let rail = EntityIdV2("rail".into());
    let round = EntityIdV2("round:1".into());
    let cap = EntityIdV2("cap:1".into());
    let exact = |s: &KernelSessionV2, id: &EntityIdV2, z| {
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        }) = s.entity(id)
        else {
            panic!("old graph has lost {id:?}");
        };
        assert!(curve.control_points.iter().all(|p| p.pos.z == z));
    };
    exact(&s, &rail, 5e-10);
    exact(&s, &round, 0.);
    exact(&s, &cap, 0.);
    let graph = s.document_graph().unwrap().clone();
    s.execute(Cmd::Undo {}).unwrap();
    assert!(s.entity(&cap).is_none());
    exact(&s, &round, 0.);
    s.execute(Cmd::Undo {}).unwrap();
    assert!(s.entity(&round).is_none());
    exact(&s, &rail, 5e-10);
    s.execute(Cmd::Redo {}).unwrap();
    s.execute(Cmd::Redo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&graph));
    exact(&s, &round, 0.);
    exact(&s, &cap, 0.);
}

fn rounded_elevated_case() -> Value {
    let mut case: Value = serde_json::from_str(DECIMAL).unwrap();
    case["commands"][0]["controls"] =
        json!([[0., 0., 3.17, 1.], [6., 0., 3.17, 1.], [6., 4., 3.17, 1.]]);
    let op = &mut case["commands"][1]["edits"][0];
    op["chart"]["origin"] = json!({"x":0.,"y":0.,"z":0.});
    op["pick"] = json!([2., -1.]);
    op["corner"] = json!("round");
    case
}

#[test]
fn round_single_side_uses_true_parallel_elevation_when_legacy_cannot() {
    let (mut s, edit) = setup(&mut rounded_elevated_case());
    bind_rail(&mut s, EntityIdV2("rail".into()));
    let graph = s.document_graph().unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let KernelOutputV2::Preview { lease, change } = s
        .execute(Cmd::Preview {
            owner: "round-source-elevation".into(),
            base_revision: rev,
            edit: Box::new(edit),
        })
        .unwrap()
        .output
    else {
        panic!("expected graph-bound Round preview")
    };
    assert_eq!(change.document_upserted.len(), 1);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let id = EntityIdV2("sharp:1".into()); // Same fixture prefix; this op's corner is Round.
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    }) = s.preview_entity(&lease, &id).unwrap()
    else {
        panic!("expected exact rational curve");
    };
    assert_eq!(curve.degree, 2);
    assert!(!curve.closed);
    assert!(curve.control_points.iter().all(|cp| cp.pos.z == 3.17));
    assert_eq!(curve.start_point(), Vec3::new(0., -0.625, 3.17));
    assert_eq!(curve.end_point(), Vec3::new(6.625, 4., 3.17));
    let diag = 0.625 * 0.5_f64.sqrt();
    assert!(
        curve
            .evaluate(1.5)
            .distance(Vec3::new(6. + diag, -diag, 3.17))
            < 1e-12
    );
    let expected = curve.clone();
    assert_eq!(
        s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
        rev + 1
    );
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "new-elevation-cold",
        &s.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert!(cold.entity(&id).is_none());
    assert_eq!(cold.document_graph(), Some(&graph));
    cold.execute(Cmd::Redo {}).unwrap();
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    }) = cold.entity(&id)
    else {
        panic!("Round replay");
    };
    assert_eq!(curve, &expected);
}

#[test]
fn round_elevated_chain_with_real_departure_from_plane_still_refuses() {
    let mut case = rounded_elevated_case();
    case["commands"][0]["controls"][2][2] = json!(3.17001);
    let (mut s, edit) = setup(&mut case);
    let previous = s.export_checkpoint_json().unwrap();
    assert!(s.execute(edit).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), previous);
}
