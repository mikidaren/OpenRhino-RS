use super::*;
use crate::brep::v2::{
    session_document::{DocumentEditV2, DocumentLayerV2, DocumentIdV2, DocumentObjectV2,
        DocumentObjectModeV2, DocumentOwnerV2, DocumentGeometryV2, DocumentGraphV2},
    ShellKind, Surface3D,
};
use serde_json::{json, Value};

fn id(s: &str) -> EntityIdV2 { EntityIdV2(s.into()) }
fn uid(n: u32) -> DocumentIdV2 { DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}")) }
fn command(wire: Value) -> KernelCommandV2 { serde_json::from_value(wire).unwrap() }

fn scene() -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("subobject-copy").unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("source".into()),
        placement: RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap(),
        width: 2., depth: 3., height: 4.,
    }).unwrap();
    s.execute(KernelCommandV2::DocumentEdit { edit: DocumentEditV2::Initialize(DocumentLayerV2 {
        id: uid(10), name: "Named host layer".into(), parent: None, material: None,
        color: [2, 3, 4, 0], plot_color: [0; 4], plot_weight_mm: 0.2,
        visible: true, locked: false, expanded: true,
    }) }).unwrap();
    s.execute(KernelCommandV2::DocumentEdit { edit: DocumentEditV2::Attach(vec![DocumentObjectV2 {
        id: uid(1), name: "Original solid".into(), owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal, layer: uid(10), material: None,
        material_source: session_document::DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: id("source") },
    }]) }).unwrap();
    s
}

fn point(x: f64, y: f64, z: f64) -> Value { json!({"x":x,"y":y,"z":z}) }
fn copy_wire(source: Value, transform: Value) -> Value {
    // Native lineage inherits this actual source layer even when not echoed.
    json!({"type":"copy_transform_subobject","source":source,"output_id":"extract",
        "object_id":uid(2), "transform":transform})
}
fn copied_graph(g: &DocumentGraphV2, prior: &DocumentGraphV2) {
    assert_eq!(g.layers, prior.layers);
    assert!(g.objects.contains(&prior.objects[0]));
    assert_eq!(g.objects.len(), 2);
    let row = g.objects.iter().find(|r| r.id == uid(2)).unwrap();
    assert_eq!(row.layer, uid(10));
    assert_eq!(row.geometry, DocumentGeometryV2::SessionEntity { id:id("extract") });
}

fn positions(e: &KernelEntityV2) -> Vec<[f64;3]> {
    let row = |p: Vec3| [p.x,p.y,p.z];
    let mut pts = match e {
        KernelEntityV2::Body { body } => {
            assert_eq!(body.id,BodyId("extract".into()));
            assert_eq!(body.shells.len(),1);
            assert_eq!(body.shells[0].kind,ShellKind::Open);
            assert_eq!(body.faces.len(),1);
            assert!(matches!(&body.faces[0].surface,Surface3D::Plane { .. }));
            assert_eq!((body.vertices.len(),body.edges.len()),(4,4));
            assert_eq!(body.faces[0].id.0,"f1");
            validate::validate(body,1e-9).unwrap();
            let display = crate::brep::v2::tessellate::tessellate(body,0.01).unwrap();
            assert_eq!(display.triangle_face_ids.iter().cloned().collect::<BTreeSet<_>>(),
                       BTreeSet::from([body.faces[0].id.clone()]));
            assert_eq!(display.edge_segment_ids.iter().cloned().collect::<BTreeSet<_>>(),
                       body.edges.iter().map(|e| e.id.clone()).collect());
            body.vertices.iter().map(|v| row(body.placement.world_point(v.position).unwrap())).collect()
        }
        KernelEntityV2::Curve { id: key, curve: Curve3D::Line { start,end } } => {
            assert_eq!(key,&id("extract"));vec![row(*start),row(*end)]
        }
        KernelEntityV2::Point { id: key, point } => {
            assert_eq!(key,&id("extract"));vec![row(*point)]
        }
        other => panic!("wrong exact extraction kind: {other:?}"),
    };
    pts.sort_by(|a,b| a.iter().zip(b).map(|(a,b)|a.partial_cmp(b).unwrap())
        .find(|order| !order.is_eq()).unwrap_or(std::cmp::Ordering::Equal));
    pts
}

#[test]
fn transformed_subobject_copy_previews_exact_native_geometry_and_commits_once() {
    let face = json!({"kind":"face","body":"source","face":"f1"});
    for (label, source, transform, expected) in [
        ("rotate3d", face.clone(), json!({"kind":"rotate","world_pivot":point(0.,0.,0.),
            "world_axis":point(0.,0.,1.),"quarter_turns":1}),
            vec![[-3.,0.,4.],[-3.,2.,4.],[0.,0.,4.],[0.,2.,4.]]),
        ("mirror", face, json!({"kind":"mirror","world_axis":"x","world_coordinate":0.}),
            vec![[-2.,0.,4.],[-2.,3.,4.],[0.,0.,4.],[0.,3.,4.]]),
        ("scale1d", json!({"kind":"edge","body":"source","edge":"e1"}),
            json!({"kind":"scale","world_pivot":point(0.,0.,0.),"factors":point(2.,1.,1.)}),
            vec![[0.,3.,0.],[4.,3.,0.]]),
        ("scale2d", json!({"kind":"vertex","body":"source","vertex":"v7"}),
            json!({"kind":"scale","world_pivot":point(0.,0.,0.),"factors":point(2.,2.,1.)}),
            vec![[4.,6.,4.]]),
    ] {
        let mut s = scene();
        let before = s.export_checkpoint_json().unwrap();
        let source_record = s.entity(&id("source")).unwrap().clone();
        let graph = s.document_graph().unwrap().clone();
        let r = s.revision();
        let depth = s.history_depths();
        let wire = copy_wire(source, transform);
        let cmd = command(wire.clone());
        assert!(cmd.is_mutating());
        assert_eq!(serde_json::to_value(&cmd).unwrap()["transform"],wire["transform"]);
        let preview = |s: &mut KernelSessionV2| {
            let out = s.execute(KernelCommandV2::Preview {
                owner: format!("copy-{label}"), base_revision:r, edit:Box::new(cmd.clone()),
            }).unwrap().output;
            let KernelOutputV2::Preview { lease,change } = out else { panic!("no native shadow") };
            assert_eq!(change.upserted,vec![id("extract")]);
            assert!(change.removed.is_empty());
            assert!(s.entity(&id("extract")).is_none());
            assert_eq!(s.document_graph().unwrap(),&graph);
            let e=s.preview_entity(&lease,&id("extract")).unwrap().unwrap();
            assert_eq!(positions(e),expected,"{label}");
            copied_graph(s.preview_document_graph(&lease).unwrap().unwrap(),&graph);
            assert_eq!(s.export_checkpoint_json().unwrap(),before);
            lease
        };
        let lease=preview(&mut s);
        s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let lease=preview(&mut s);
        let predicted=s.preview_entity(&lease,&id("extract")).unwrap().unwrap().clone();
        assert_eq!(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap().revision,r+1);
        assert_eq!(s.history_depths(),(depth.0+1,0));
        assert_eq!(s.entity(&id("source")),Some(&source_record));
        assert_eq!(s.entity(&id("extract")),Some(&predicted));
        copied_graph(s.document_graph().unwrap(),&graph);
        let archive=s.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("copy-cold",&archive).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
        assert_eq!(cold.entity(&id("extract")),Some(&predicted));
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id("extract")).is_none());
        assert_eq!(cold.entity(&id("source")),Some(&source_record));
        assert_eq!(cold.document_graph().unwrap(),&graph);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.entity(&id("extract")),Some(&predicted));
        copied_graph(cold.document_graph().unwrap(),&graph);
    }
}

#[test]
fn failed_subobject_copy_never_publishes_the_untransformed_intermediate() {
    let mut s=scene();
    let before=s.export_checkpoint_json().unwrap();
    let rejected=copy_wire(json!({"kind":"face","body":"source","face":"f1"}),
        json!({"kind":"scale","world_pivot":point(0.,0.,0.),"factors":point(0.,1.,1.)}));
    assert!(s.execute(command(rejected)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
}

#[test]
fn mirror_copy_of_a_tilted_face_keeps_the_world_plane_and_source() {
    let mut s = KernelSessionV2::new("tilted-mirror-copy").unwrap();
    // World-space X is not the face normal: the top is tilted about world X.
    let frame = tomo_geom::Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::new(0., 0.6, 0.8),
        normal: Vec3::new(0., -0.8, 0.6),
    };
    s.execute(KernelCommandV2::Box {
        id: BodyId("source".into()), placement: RigidPlacement::try_from(frame).unwrap(),
        width: 2., depth: 3., height: 4.,
    }).unwrap();
    let source = s.entity(&id("source")).unwrap().clone();
    s.execute(command(json!({
        "type":"copy_transform_subobject",
        "source":{"kind":"face","body":"source","face":"f1"},"output_id":"extract",
        "transform":{"kind":"mirror","world_axis":"x","world_coordinate":0.5}
    }))).unwrap();
    // Analytic map of the local face (x,y,4): (1-x, 0.6y-3.2, 0.8y+2.4).
    let actual = positions(s.entity(&id("extract")).unwrap());
    for (x, y) in [(0.,0.), (0.,3.), (2.,0.), (2.,3.)] {
        let expected = Vec3::new(1.-x, 0.6*y-3.2, 0.8*y+2.4);
        assert!(actual.iter().any(|p| Vec3::new(p[0],p[1],p[2]).distance(expected) < 1e-12));
    }
    assert_eq!(s.entity(&id("source")), Some(&source));
}

#[test]
fn reflected_cubic_rational_edge_copy_preserves_knots_and_weights() {
    use crate::{ControlPoint, NurbsCurve};
    let mut s = KernelSessionV2::new("cubic-edge-copy").unwrap();
    let section = NurbsCurve::new(3, vec![0.,0.,0.,0.,1.,1.,1.,1.],
        vec![
            ControlPoint::new(Vec3::new(0.,0.,0.),1.),
            ControlPoint::new(Vec3::new(0.5,0.,1.),0.5),
            ControlPoint::new(Vec3::new(1.5,0.,0.5),1.5),
            ControlPoint::new(Vec3::new(2.,0.,0.),1.),
        ], false).unwrap();
    s.execute(KernelCommandV2::Sweep1 {
        id: BodyId("source".into()),
        placement: RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap(),
        rail: Curve3D::Line { start: Vec3::zero(), end: Vec3::unit_y() * 3. },
        profile: Curve3D::NurbsCurve { curve: section.clone() },
    }).unwrap();
    let source = s.entity(&id("source")).unwrap().clone();
    let KernelEntityV2::Body { body } = &source else { panic!("expected native sweep") };
    let edge = body.edges.iter().find(|e|
        matches!(&e.curve, Curve3D::NurbsCurve { curve } if curve == &section)
    ).unwrap();
    let edge_id = edge.id.clone();
    s.execute(command(json!({
        "type":"copy_transform_subobject",
        "source":{"kind":"edge","body":"source","edge":edge_id},"output_id":"extract",
        "transform":{"kind":"mirror","world_axis":"x","world_coordinate":0.5}
    }))).unwrap();
    let KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. } =
        s.entity(&id("extract")).unwrap() else { panic!("lost the rational master") };
    assert_eq!((curve.degree, &curve.knots, curve.closed), (3, &section.knots, section.closed));
    for (actual, original) in curve.control_points.iter().zip(&section.control_points) {
        assert_eq!(actual.weight.to_bits(), original.weight.to_bits());
        assert_eq!(actual.pos, Vec3::new(1.-original.pos.x, original.pos.y, original.pos.z));
    }
    assert_eq!(curve.control_points.len(), section.control_points.len());
    assert_eq!(s.entity(&id("source")), Some(&source));
}

fn reflected_bound_copy_wire() -> Value {
    copy_wire(json!({"kind":"face","body":"source","face":"f1"}),
        json!({"kind":"mirror","world_axis":"x","world_coordinate":0.5}))
}

#[test]
fn transformed_copy_cannot_commit_a_stale_lease() {
    let mut s = scene();
    let revision = s.revision();
    let result = s.execute(KernelCommandV2::Preview {
        owner: "retire-copy".into(), base_revision: revision, edit: Box::new(command(reflected_bound_copy_wire())),
    }).unwrap();
    let KernelOutputV2::Preview { lease, .. } = result.output else { panic!("expected native preview") };
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(KernelCommandV2::Redo {}).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert!(s.entity(&id("extract")).is_none());
}

#[test]
fn transformed_copy_does_not_drop_a_bound_source_layer() {
    let mut s = scene();
    let before = s.export_checkpoint_json().unwrap();
    let mut unbound = reflected_bound_copy_wire();
    unbound.as_object_mut().unwrap().remove("object_id");
    assert!(s.execute(command(unbound)).is_err(),
        "a copy of a bound source must not escape its layer on missing destination UUID");
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let original = s.document_graph().unwrap().clone();
    let mut wrong_layer = reflected_bound_copy_wire();
    wrong_layer["layer"] = json!(uid(99)); // source layer is authoritative, regardless of this echo
    s.execute(command(wrong_layer)).unwrap();
    copied_graph(s.document_graph().unwrap(), &original);
}

#[test]
fn transformed_copy_cannot_reuse_a_retired_output_id() {
    let mut s = scene();
    s.execute(command(reflected_bound_copy_wire())).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&id("extract")).is_none());
    let before = s.export_checkpoint_json().unwrap();
    let mut reused = reflected_bound_copy_wire();
    reused["object_id"] = json!(uid(3)); // the UUID is fresh, only the geometry ID is retired
    assert!(s.execute(command(reused)).is_err(), "retired geometry ID was reused");
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
