use crate::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2, PreviewLeaseV2},
        session::{
            session_batch_types::{BatchAlignAnchorV2 as Anchor, BatchTargetV2, BatchTransformV2},
            KernelSessionV2,
        },
        Curve3D,
    },
    NurbsCurve,
};
use tomo_geom::Vec3;

fn id(s: &str) -> EntityIdV2 { EntityIdV2(s.into()) }
fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
fn create(s: &mut KernelSessionV2, id: &EntityIdV2, degree: usize, knots: Vec<f64>, controls: &[[f64;4]], closed: bool) {
    s.execute(Cmd::NurbsCurve { id: id.clone(), degree, knots, controls: controls.to_vec(), closed }).unwrap();
}
fn cubic_knots(end: f64) -> Vec<f64> { vec![0.,0.,0.,0.,end,end,end,end] }
fn align(ids: &[EntityIdV2], direction: Vec3, reference: Vec3, anchor: Anchor) -> Cmd {
    Cmd::TransformBatch {
        targets: ids.iter().cloned().map(|id| BatchTargetV2::Entity { id }).collect(),
        transform: BatchTransformV2::AlignAlong { world_direction: direction, world_reference: reference, anchor },
    }
}
fn preview(s: &mut KernelSessionV2, edit: Cmd) -> PreviewLeaseV2 {
    let KernelOutputV2::Preview { lease, .. } = s.execute(Cmd::Preview {
        owner: "oblique-spline".into(), base_revision: s.revision(), edit: Box::new(edit),
    }).unwrap().output else { panic!("expected native preview"); };
    lease
}
fn native(entity: &KernelEntityV2) -> &NurbsCurve {
    let KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. } = entity
        else { panic!("NURBS master was replaced"); };
    curve
}
fn bits(p: Vec3) -> [u64; 3] { [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()] }
fn assert_translation(source: &KernelEntityV2, actual: &KernelEntityV2, delta: Vec3) {
    let (a, b) = (native(source), native(actual));
    assert_eq!(a.degree, b.degree);
    assert_eq!(a.closed, b.closed);
    assert_eq!(a.domain(), b.domain());
    assert!(a.knots.iter().map(|x| x.to_bits()).eq(b.knots.iter().map(|x| x.to_bits())));
    assert_eq!(a.control_points.len(), b.control_points.len());
    for (x,y) in a.control_points.iter().zip(&b.control_points) {
        assert_eq!(x.weight.to_bits(), y.weight.to_bits());
        assert!(((y.pos - x.pos) - delta).length() <= 1.25e-8);
    }
}

#[test]
fn oblique_nurbs_align_previews_cancels_commits_and_cold_replays_exact_master() {
    let mut s = KernelSessionV2::new("exact-spline-align").unwrap();
    let curve = id("spline");
    create(&mut s, &curve, 3, cubic_knots(1.), &[
        [0.,0.,0.,1.], [1.,2.5,0.,0.5], [2.,2.5,0.,0.5], [3.,0.,0.,1.],
    ], false);
    let source = s.entity(&curve).unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    let edit = align(&[curve.clone()], v(0.,1.,1.), v(0.,2.,0.), Anchor::Max);
    let lease = preview(&mut s, edit.clone());
    let ghost = s.preview_entity(&lease, &curve).unwrap().unwrap().clone();
    // Max y=1.5 attained at t=.5, not the pole maximum of 2.5.
    assert_translation(&source, &ghost, v(0.,0.25,0.25));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(s.revision(), revision);
    s.execute(Cmd::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let lease = preview(&mut s, edit);
    s.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), revision+1);
    assert_eq!(s.entity(&curve), Some(&ghost));

    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
    assert_eq!(cold.entity(&curve), Some(&ghost));
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.entity(&curve), Some(&source));
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.entity(&curve), Some(&ghost));
}

#[test]
fn oblique_nurbs_align_periodic_and_trimmed_stay_in_their_own_native_domains() {
    let mut s = KernelSessionV2::new("periodic-and-trim-align").unwrap();
    let (periodic, trimmed) = (id("lap"), id("trim"));
    create(&mut s, &periodic, 2, (0..=8).map(f64::from).collect(), &[
        [0.,0.,0.,1.], [1.,2.,0.,1.], [2.,0.,0.,1.], [1.,-1.,1.,1.],
        [0.,0.,0.,1.], [1.,2.,0.,1.],
    ], true);
    create(&mut s, &trimmed, 3, cubic_knots(0.25), &[
        [0.,0.,0.,1.], [0.25,0.5,0.,1.], [0.5,0.875,0.,1.], [0.75,1.125,0.,1.],
    ], false);
    let lap = s.entity(&periodic).unwrap().clone();
    let part = s.entity(&trimmed).unwrap().clone();
    s.execute(align(&[periodic.clone(), trimmed.clone()], v(0.,1.,1.), v(0.,2.,0.), Anchor::Max)).unwrap();
    let closed = s.entity(&periodic).unwrap();
    assert_translation(&lap, closed, v(0.,0.25,0.25));
    assert_eq!(&native(closed).control_points[..2], &native(closed).control_points[4..]);
    assert_translation(&part, s.entity(&trimmed).unwrap(), v(0.,0.4375,0.4375));
}

#[test]
fn oblique_nurbs_align_zero_projection_does_not_rewrite_control_bits() {
    let mut s = KernelSessionV2::new("exact-zero-spline-align").unwrap();
    let curve = id("in-plane");
    create(&mut s, &curve, 3, cubic_knots(1.), &[
        [0.,-0.,0.,1.], [1.,2.,-2.,0.5], [2.,3.,-3.,0.5], [3.,0.,0.,1.],
    ], false);
    let source = native(s.entity(&curve).unwrap()).control_points.iter().map(|p| bits(p.pos)).collect::<Vec<_>>();
    s.execute(align(&[curve.clone()], v(0.,1.,1.), v(0.,0.,0.), Anchor::Center)).unwrap();
    assert!(native(s.entity(&curve).unwrap()).control_points.iter().map(|p| bits(p.pos)).eq(source));
}

#[test]
fn oblique_nurbs_align_unrepresentable_required_shift_does_not_publish_batch() {
    let mut s = KernelSessionV2::new("unrepresentable-spline-align").unwrap();
    let (good, survey) = (id("a-ordinary-local"), id("z-unrepresentable"));
    let b = 2_f64.powi(54);
    create(&mut s, &good, 3, cubic_knots(1.), &[
        [0.,0.,0.,1.], [1.,1.,0.,1.], [2.,2.,0.,1.], [3.,3.,0.,1.],
    ], false);
    create(&mut s, &survey, 3, cubic_knots(1.), &[
        [b,-b,0.,1.], [b,-b+4.,1.,1.], [b,-b+4.,2.,1.], [b,-b,3.,1.],
    ], false);
    let (n, q) = (v(1.,1.,0.), v(b,-b+4.,0.));
    let good_draft = preview(&mut s, align(&[good.clone()], n, q, Anchor::Max));
    assert_translation(s.entity(&good).unwrap(), s.preview_entity(&good_draft, &good).unwrap().unwrap(), v(-1.,-1.,0.));
    s.execute(Cmd::CancelPreview { lease: good_draft }).unwrap();

    let checkpoint = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    // True maximum x+y=3 vs. reference support 4: required changes
    // of +0.5 m in x and y are both lost on these original float grids.
    let edit = align(&[good, survey], n, q, Anchor::Max);
    let error = s.execute(Cmd::Preview {
        owner: "oblique-spline".into(), base_revision: revision, edit: Box::new(edit.clone()),
    }).unwrap_err();
    assert!(error.to_string().contains("stored alignment displacement"), "{error}");
    assert!(s.active_preview().is_none());
    assert!(s.execute(edit).is_err());
    assert_eq!(s.revision(), revision);
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
}

#[test]
fn oblique_rational_spline_alignment_does_not_require_sub_ulp_source_support() {
    let mut s = KernelSessionV2::new("rational-spline-survey-offset").unwrap();
    let curve = id("rational-survey");
    let b = 2_f64.powi(27);
    create(
        &mut s, &curve, 2, vec![0., 0., 0., 1., 1., 1.],
        &[[0., b, 0., 1.], [1., b+1., 0., 2.], [2., b, 0., 1.]], false,
    );
    let source = s.entity(&curve).unwrap().clone();
    let edit = align(&[curve.clone()], v(0.,1.,1.), v(0.,0.,0.), Anchor::Max);
    let lease = preview(&mut s, edit);
    let moved = native(s.preview_entity(&lease, &curve).unwrap().unwrap());
    // With positive weights [1,2,1], the exact maximum at t=.5 is
    // (1/3)*endpoint_y + (2/3)*internal_y + the common z.
    let p = moved.control_points[0].pos;
    let middle = moved.control_points[1].pos;
    let end = moved.control_points[2].pos;
    assert_eq!(p.y, end.y);
    assert_eq!(p.z, middle.z);
    assert_eq!(p.z, end.z);
    assert!(((p.y + p.z) + (middle.y - p.y) * (2. / 3.)).abs() <= 1e-7);
    let dz = -(b + 2. / 3.) * 0.5;
    for (old, new) in native(&source).control_points.iter().zip(&moved.control_points) {
        assert_eq!(old.weight.to_bits(), new.weight.to_bits());
        assert_eq!(old.pos.x, new.pos.x);
        assert!(((new.pos.y - old.pos.y) - dz).abs() <= 5e-8);
        assert!((new.pos.z - dz).abs() <= 5e-8);
    }
    assert_eq!(native(&source).knots, moved.knots);
    s.execute(Cmd::CommitPreview { lease }).unwrap();
}

#[test]
fn oblique_spline_projection_keeps_exact_dot_before_rounded_normalization() {
    let mut s = KernelSessionV2::new("cancelled-oblique-projection").unwrap();
    let curve = id("survey-normal-line");
    let b = 2_f64.powi(27);
    let (x, y) = (3.*b + 1., -b);
    create(
        &mut s, &curve, 3, cubic_knots(1.),
        &[[x,y,0.,1.], [x,y,1.,1.], [x,y,2.,1.], [x,y,3.,1.]], false,
    );
    let edit = align(&[curve.clone()], v(1.,3.,0.), v(0.,0.,0.), Anchor::Max);
    let lease = preview(&mut s, edit);
    let moved = native(s.preview_entity(&lease, &curve).unwrap().unwrap());
    for (i, p) in moved.control_points.iter().enumerate() {
        assert_eq!(p.pos.z, i as f64);
        assert_eq!(p.weight, 1.);
        assert!((p.pos.y.mul_add(3., p.pos.x) / 3.).abs() <= 1e-7);
        assert!(((p.pos.x - x) + 0.1).abs() <= 5e-8);
        assert!(((p.pos.y - y) + 0.3).abs() <= 5e-8);
    }
    s.execute(Cmd::CommitPreview { lease }).unwrap();
}
