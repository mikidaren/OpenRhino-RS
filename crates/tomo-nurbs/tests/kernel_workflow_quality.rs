//! Public-command replays for exact edits that must not publish substitute geometry.
use serde_json::Value;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
    measure,
    session::KernelSessionV2,
    validate, Curve3D, ShellKind,
};

fn setup(name: &str, fixture: &str) -> (KernelSessionV2, Cmd) {
    let mut value: Value = serde_json::from_str(fixture).unwrap();
    let mut commands: Vec<Cmd> = serde_json::from_value(value["commands"].take()).unwrap();
    let last = commands.pop().unwrap();
    let mut session = KernelSessionV2::new(name).unwrap();
    for cmd in commands {
        session.execute(cmd).unwrap();
    }
    (session, last)
}

#[test]
fn a_resolved_five_micrometre_vertex_warp_gets_real_face_topology() {
    let (mut s, edit) = setup(
        "resolved-microwarp",
        include_str!("../../../corpus/failures/kernel/subobject-resolved-microwarp.json"),
    );
    let sid = EntityIdV2("stock".into());
    let original = s.body(&sid).unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let preview = s
        .execute(Cmd::Preview {
            owner: "workflow-quality".into(),
            base_revision: rev,
            edit: Box::new(edit),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = preview.output else {
        panic!("missing preview")
    };
    assert_eq!(change.topology.split.len(), 1);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let Some(KernelEntityV2::Body { body: staged }) = s.preview_entity(&lease, &sid).unwrap()
    else {
        panic!("missing native body in preview");
    };
    let staged = staged.clone();
    validate::validate(&staged, 1e-9).unwrap();
    assert!(matches!(staged.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
    assert_eq!(
        (
            staged.vertices.len(),
            staged.edges.len(),
            staged.faces.len()
        ),
        (8, 13, 7)
    );
    for v in &original.vertices {
        let updated = staged.vertices.iter().find(|p| p.id == v.id).unwrap();
        let by = if v.id.0 == "v4" {
            Vec3::new(0., 0., 5e-6)
        } else {
            Vec3::zero()
        };
        assert_eq!(updated.position, v.position + by);
    }
    let eps = 5e-6;
    let dvol = 8. * eps / 3.;
    let wanted_v = 64. + dvol;
    let wanted_a = 96. + 4. * eps + 8. * ((1. + 2. * (eps / 4_f64).powi(2)).sqrt() - 1.);
    let wanted_c =
        (Vec3::new(2., 2., 2.) * 64. + Vec3::new(1., 1., 4. + eps / 4.) * dvol) * wanted_v.recip();
    let actual = measure::measure(&staged).unwrap();
    assert!((actual.volume - wanted_v).abs() < 2e-9);
    assert!((actual.area - wanted_a).abs() < 2e-9);
    assert!(actual.centroid.distance(wanted_c) < 2e-9);
    assert_eq!(
        s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
        rev + 1
    );
    let current = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("workflow-quality-cold", &current).unwrap();
    assert_eq!(cold.body(&sid).unwrap(), &staged);
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.body(&sid).unwrap(), &original);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&sid).unwrap(), &staged);
}

#[test]
fn finite_spatial_extend_uses_the_original_authored_endpoint() {
    let (mut s, edit) = setup(
        "terminal-not-reprojected",
        include_str!("../../../corpus/failures/kernel/extend-exact-terminal-not-reprojected.json"),
    );
    let source = EntityIdV2("rail".into());
    let knife = EntityIdV2("knife".into());
    let original_knife = s.entity(&knife).unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let reply = s
        .execute(Cmd::Preview {
            owner: "workflow-quality".into(),
            base_revision: rev,
            edit: Box::new(edit),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = reply.output else {
        panic!("missing preview")
    };
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::Line { start, end },
        ..
    }) = s.preview_entity(&lease, &source).unwrap()
    else {
        panic!("missing exact line");
    };
    assert_eq!(
        (*start, *end),
        (Vec3::new(-1., -1., 0.), Vec3::new(1., 1., 0.))
    );
    assert_eq!(
        s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
        rev + 1
    );
    assert_eq!(s.entity(&knife).unwrap(), &original_knife);
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::Line { end, .. },
        ..
    }) = s.entity(&source)
    else {
        panic!("missing committed line");
    };
    assert_eq!(*end, Vec3::new(1., 1., 0.));
}

#[test]
fn an_overflowing_multiple_offset_never_publishes_an_unmoved_copy() {
    let (mut s, edit) = setup(
        "offset-overflow",
        include_str!("../../../corpus/failures/kernel/offset-multiple-overflow-no-duplicate.json"),
    );
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    assert!(s
        .execute(Cmd::Preview {
            owner: "workflow-quality".into(),
            base_revision: rev,
            edit: Box::new(edit.clone())
        })
        .is_err());
    assert!(s.execute(edit).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert!(s.entity(&EntityIdV2("b_1".into())).is_none());
    assert!(s.entity(&EntityIdV2("b_2".into())).is_none());
}

#[test]
fn spatial_extend_does_not_treat_a_collinear_interval_as_an_isolated_stop() {
    let mut data: Value = serde_json::from_str(include_str!(
        "../../../corpus/failures/kernel/extend-exact-terminal-not-reprojected.json"
    ))
    .unwrap();
    // Sloped spatial continuation: both knife vertices are exactly on the
    // source support. The first is not an isolated finite intersection.
    data["commands"][0]["start"]["z"] = serde_json::json!(-1.);
    data["commands"][1]["start"] = serde_json::json!({"x":1., "y":1., "z":1.});
    data["commands"][1]["end"] = serde_json::json!({"x":2., "y":2., "z":2.});
    let (mut s, edit) = setup("no-collinear-terminal", &data.to_string());
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(edit).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
