#[test]
fn curved_opening_copy_twice_checkpoint_undo_redo_and_tamper_refusal() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    let mut doc = KernelSessionV2::new("authored").unwrap();
    let b = wall();
    let raw = measure::measure(&b).unwrap();
    doc.execute(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(&b).unwrap(),
    })
    .unwrap();
    doc.execute(KernelCommandV2::CutOpening {
        body: b.id.clone(),
        outer_face: FaceId("side:0:0".into()),
        inner_face: FaceId("side:0:2".into()),
        angle_range: rng(0.3, 0.8),
        sweep_range: rng(0.25, 0.75),
    })
    .unwrap();
    let key = |s: &str| EntityIdV2(s.into());
    let original = doc.body(&key("wall")).unwrap().clone();
    let mass = measure::measure(&original).unwrap();
    assert!((raw.volume - mass.volume - 9.).abs() < 1e-10);
    let arch = doc.export_checkpoint_json().unwrap();
    let mut doc = KernelSessionV2::import_checkpoint_json("cold", &arch).unwrap();
    for (from, to) in [("wall", "一:层"), ("一:层", "二:层")] {
        doc.execute(KernelCommandV2::Copy {
            body: BodyId(from.into()),
            new_body: BodyId(to.into()),
        })
        .unwrap();
        let copied = doc.body(&key(to)).unwrap();
        assert_eq!(measure::measure(copied).unwrap(), mass);
        assert!(copied
            .vertices
            .iter()
            .all(|v| original.vertices.iter().all(|base| base.id != v.id)));
        let mesh = tessellate::tessellate(copied, 0.005).unwrap();
        assert!(mesh
            .triangle_face_ids
            .iter()
            .all(|id| copied.faces.iter().any(|f| &f.id == id)));
    }
    let twice = doc.body(&key("二:层")).unwrap().clone();
    let mut broken = twice.clone();
    let p = aperture(&broken).unwrap();
    let first = p.vertices.iter().next().unwrap().clone();
    let v = broken.vertices.iter_mut().find(|v| v.id == first).unwrap();
    v.position.x = v.position.x.next_up();
    assert!(validate::validate(&broken, 1e-9).is_err());
    let mut broken = twice.clone();
    let cid = aperture(&broken)
        .unwrap()
        .coedges
        .iter()
        .next()
        .unwrap()
        .clone();
    broken
        .coedges
        .iter_mut()
        .find(|c| c.id == cid)
        .unwrap()
        .twin = None;
    assert!(validate::validate(&broken, 1e-9).is_err());
    let mut broken = twice.clone();
    let id = aperture(&broken).unwrap().outer.id.clone();
    broken
        .faces
        .iter_mut()
        .find(|f| f.id == id)
        .unwrap()
        .inner_loops[0] = LoopId("spoof:radial-cut/outer".into());
    assert!(validate::validate(&broken, 1e-9).is_err());
    let p = aperture(&twice).unwrap();
    assert!(cut_radial_opening(
        &twice,
        &p.outer.id,
        &p.inner.id,
        rng(1., 1.3),
        rng(0.2, 0.5),
        1e-9
    )
    .is_err());
    doc.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(doc.body(&key("二:层")).is_err());
    doc.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(doc.body(&key("一:层")).is_err());
    assert_eq!(doc.body(&key("wall")).unwrap(), &original);
    let arch = doc.export_checkpoint_json().unwrap();
    let mut doc = KernelSessionV2::import_checkpoint_json("reopened", &arch).unwrap();
    doc.execute(KernelCommandV2::Redo {}).unwrap();
    doc.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(doc.body(&key("二:层")).unwrap(), &twice);
}
