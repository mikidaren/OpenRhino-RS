//! Survey-datum metamorphic regression, with independent planar area/volume
//! oracles. The same actual local stock/cutter geometry is used at every datum.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::{
    placement::PlacementError,
    v2::{
        boolean::ops::BooleanOpV2,
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2, KernelStepSchemaV2},
        measure::measure,
        primitives::create_box,
        projection::{project_body_edges_exact, ProjectionFrame, ProjectionView},
        session::{KernelSessionErrorV2, KernelSessionV2},
        step_io::read_step,
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
        validate::validate,
        BodyId, BrepBodyV2, BrepV2Error, RigidPlacement,
    },
};

const TOL: f64 = 1e-9;
const T: f64 = 5. / 1024.;
fn placement(origin: Vec3) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .unwrap()
}
fn prism(id: &str, x: [f64; 2], y: [f64; 2], h: f64, p: RigidPlacement) -> BrepBodyV2 {
    let corners = [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]];
    let mut b = create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., h),
        TOL,
    )
    .unwrap();
    b.placement = p;
    b
}
fn start(a: &BrepBodyV2, b: &BrepBodyV2) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("g3-survey-doorway").unwrap();
    s.import_bodies_atomic_at(0, vec![a.clone(), b.clone()])
        .unwrap();
    s
}
fn difference() -> KernelCommandV2 {
    KernelCommandV2::Boolean {
        operation: BooleanOpV2::Difference,
        left: BodyId("wall".into()),
        right: BodyId("tool".into()),
    }
}
fn local(b: &BrepBodyV2) -> BrepBodyV2 {
    let mut out = b.clone();
    out.placement = placement(Vec3::zero());
    out
}
fn near(v: f64, target: f64, eps: f64) {
    assert!(
        (v - target).abs() <= eps,
        "{v:?} vs {target:?}, epsilon {eps}"
    );
}
fn camera(o: Vec3) -> ProjectionFrame {
    ProjectionFrame::new(ProjectionView::Custom {
        origin: o,
        right: Vec3::unit_x(),
        up: Vec3::unit_y(),
        toward_viewer: Vec3::unit_z(),
    })
    .unwrap()
}
#[test]
fn survey_thin_doorway_real_difference_checkpoint_and_exact_rebased_master() {
    let id = EntityIdV2("wall".into());
    let tool_id = EntityIdV2("tool".into());
    let mut reference = None;
    for datum in [0., 1e7, 1e8] {
        let o = Vec3::new(datum, -datum, datum);
        let p = placement(o);
        let a = prism("wall", [0., 8.], [0., T], 4., p);
        let b = prism("tool", [2., 5.], [-T, 3. * T], 3., p);
        let mut s = start(&a, &b);
        let before = s.export_checkpoint_json().unwrap();
        let reply = s.execute_at(1, difference()).unwrap();
        let KernelOutputV2::Edited { change } = &reply.output else {
            panic!("not edited")
        };
        assert_eq!(change.upserted, [id.clone()]);
        assert_eq!(change.removed, [tool_id.clone()]);
        let out = s.body(&id).unwrap().clone();
        assert!(s.entity(&tool_id).is_none());
        assert_eq!(out.placement, p);
        validate(&out, TOL).unwrap();
        let local = local(&out);
        let m = measure(&local).unwrap();
        // Area of original 8*4 panel minus 3*3 notch = 23; notch
        // increases its perimeter from 24 to 30. Two panels + wall strips.
        near(m.volume, 115. / 1024., 1e-10);
        near(m.area, 23627. / 512., 1e-10);
        near(m.centroid.x, 193. / 46., 1e-10);
        near(m.centroid.y, 5. / 2048., 1e-10);
        near(m.centroid.z, 101. / 46., 1e-10);
        assert_eq!(m.bounds.min, Vec3::zero());
        assert_eq!(m.bounds.max, Vec3::new(8., T, 4.));
        // This is an exterior notch, not a through hole; all support faces
        // have natural disk topology in this fixture.
        assert_eq!(out.shells.len(), 1);
        assert!(out.faces.iter().all(|f| f.inner_loops.is_empty()));
        assert_eq!(
            out.vertices.len() as isize - out.edges.len() as isize + out.faces.len() as isize,
            2
        );
        let w = measure(&out).unwrap();
        assert_eq!(w.volume, m.volume);
        assert_eq!(w.area, m.area);
        assert_eq!(w.bounds.min, o);
        assert_eq!(w.bounds.max, o + Vec3::new(8., T, 4.));
        let c = w.centroid - o;
        for (got, expected) in [(c.x, 193. / 46.), (c.y, 5. / 2048.), (c.z, 101. / 46.)] {
            near(got, expected, T * 1e-6);
        }
        let projection = project_body_edges_exact(&out, &camera(o), TOL).unwrap();
        assert_eq!(
            projection,
            project_body_edges_exact(&local, &camera(Vec3::zero()), TOL).unwrap()
        );
        if let Some((r, topology, proj)) = &reference {
            assert_eq!(&local, r);
            assert_eq!(&change.topology, topology);
            assert_eq!(&projection, proj);
        } else {
            reference = Some((local, change.topology.clone(), projection));
        }
        let mut replay = start(&a, &b);
        assert_eq!(replay.export_checkpoint_json().unwrap(), before);
        assert_eq!(replay.execute_at(1, difference()).unwrap(), reply);
        assert_eq!(replay.body(&id).unwrap(), &out);
        assert_eq!(
            replay.export_checkpoint_json().unwrap(),
            s.export_checkpoint_json().unwrap()
        );
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&id).unwrap(), &a);
        assert_eq!(s.body(&tool_id).unwrap(), &b);
        let saved = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("g3-survey-doorway-cold", &saved).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
        assert_eq!(
            s.execute(KernelCommandV2::Redo {}).unwrap(),
            cold.execute(KernelCommandV2::Redo {}).unwrap()
        );
        assert_eq!(cold.body(&id).unwrap(), &out);
        assert_eq!(
            cold.export_checkpoint_json().unwrap(),
            s.export_checkpoint_json().unwrap()
        );
        for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
            let reply = cold
                .execute(KernelCommandV2::ExportStep {
                    entity: id.clone(),
                    schema,
                })
                .unwrap();
            let KernelOutputV2::Step { text } = reply.output else {
                panic!("not STEP")
            };
            assert!(text.contains("MANIFOLD_SOLID_BREP("));
            assert!(!text.contains("FACETED_BREP("));
            assert_eq!(read_step(&text).unwrap(), out);
        }
    }
}

#[test]
fn survey_local_precision_and_exact_move_have_distinct_admission() {
    let id = EntityIdV2("slab".into());
    let o = Vec3::new(1e8, 1e8, 1e8);
    // The small 2 nm change is enough to cross the world measurement error
    // budget, even though both local models are valid. No rounded measure.
    for (thickness, accepted) in [(0.005, true), (0.005000002, false)] {
        let b = create_box(BodyId(id.0.clone()), placement(o), 2., 1., thickness).unwrap();
        validate(&b, TOL).unwrap();
        let m = measure(&local(&b)).unwrap();
        near(m.volume, 2. * thickness, 1e-12);
        near(m.area, 4. + 6. * thickness, 1e-11);
        match measure(&b) {
            Ok(w) if accepted => {
                assert_eq!(w.area, m.area);
                assert_eq!(w.volume, m.volume);
            }
            Err(BrepV2Error::Placement(PlacementError::PrecisionLoss)) if !accepted => {}
            other => panic!("unexpected world measure for {thickness}: {other:?}"),
        }
        let mut s = KernelSessionV2::new("g3-survey-move").unwrap();
        s.import_bodies_atomic_at(0, vec![b.clone()]).unwrap();
        let prior = s.export_checkpoint_json().unwrap();
        let command = KernelCommandV2::Move {
            body: b.id.clone(),
            world_displacement: Vec3::new(0.005, 0., 0.),
        };
        assert!(matches!(
            s.execute_at(1, command),
            Err(KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }
            ))
        ));
        assert_eq!(s.export_checkpoint_json().unwrap(), prior);
        let command = KernelCommandV2::Move {
            body: b.id.clone(),
            world_displacement: Vec3::new(T, 0., 0.),
        };
        s.execute_at(1, command).unwrap();
        let moved = s.body(&id).unwrap();
        assert_eq!(moved.placement.frame().origin, o + Vec3::new(T, 0., 0.));
        assert_eq!(local(moved), local(&b));
    }
}
