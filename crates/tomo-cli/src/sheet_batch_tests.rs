use super::*;
use tomo_nurbs::brep::v2::{
    primitives::{create_box, create_cylinder},
    BodyId, RigidPlacement,
};
fn box_at(id: &str, origin: Vec3) -> BrepBodyV2 {
    create_box(
        BodyId(id.into()),
        RigidPlacement::try_from(Plane {
            origin,
            ..Plane::xy()
        })
        .unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap()
}
fn session(bodies: Vec<BrepBodyV2>) -> KernelSessionV2 {
    let mut session = KernelSessionV2::new("batch-test").unwrap();
    session
        .import_entities_atomic_at(
            0,
            bodies
                .into_iter()
                .map(|body| KernelEntityV2::Body { body })
                .collect(),
        )
        .unwrap();
    session
}
fn drawing<'a>(batch: &'a SheetBatch, name: &str) -> &'a str {
    std::str::from_utf8(&batch.files.iter().find(|(n, _)| n == name).unwrap().1).unwrap()
}
#[test]
fn sheet_batch_world_sections_roundtrip_dxf_and_index_real_planes() {
    let s = session(vec![box_at("placed", Vec3::new(10., -5., 7.))]);
    let a = build_batch(&s, &[1., 8.], -4.).unwrap();
    let again = build_batch(&s, &[1., 8.], -4.).unwrap();
    assert_eq!(a.files, again.files);
    assert_eq!(
        serde_json::from_str::<Value>(drawing(&a, "index.json")).unwrap(),
        a.index
    );
    let rows = a.index["sheets"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[2]["status"], "disjoint");
    assert!(rows[2].get("dxf").is_none());
    assert_eq!(rows[3]["area_m2"], 12.0);
    assert_eq!(rows[1]["area_m2"], 8.0);
    for (row, lo, hi) in [
        (&rows[3], [10., -5., 0.], [14., -2., 0.]),
        (&rows[1], [10., 7., 0.], [14., 9., 0.]),
    ] {
        let doc = tomo_cad::inspect_dxf(drawing(&a, row["dxf"].as_str().unwrap())).unwrap();
        assert_eq!(doc.units, CadUnits::Meters);
        assert_eq!(doc.entities.len(), 4);
        assert!(doc.entities.iter().all(|e| e.layer() == "SECTION_CUT"));
        assert_eq!(doc.bounds.min, lo);
        assert_eq!(doc.bounds.max, hi);
        let svg = drawing(&a, row["svg"].as_str().unwrap());
        assert!(svg.contains("id=\"SECTION_CUT\"") && svg.matches("<line ").count() == 4);
    }
    let elevation = tomo_cad::inspect_dxf(drawing(&a, "elevation-front.dxf")).unwrap();
    assert!(elevation
        .entities
        .iter()
        .any(|e| e.layer() == "Make2D_Visible"));
    assert!(elevation
        .entities
        .iter()
        .any(|e| e.layer() == "Make2D_Hidden"));
}
#[test]
fn sheet_batch_world_signed_axis_permutation_does_not_shift_or_swap_dimensions() {
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(3., 4., 5.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let b = create_box(BodyId("turned".into()), placement, 4., 3., 2.).unwrap();
    let s = session(vec![b]);
    let batch = build_batch(&s, &[6.], 7.).unwrap();
    let doc = tomo_cad::inspect_dxf(drawing(&batch, "level-01-body-01-plan.dxf")).unwrap();
    assert_eq!(doc.bounds.min, [3., 4., 0.]);
    assert_eq!(doc.bounds.max, [5., 8., 0.]);
    assert_eq!(batch.index["sheets"][2]["area_m2"], 8.0);
}
#[test]
fn sheet_batch_bodies_order_and_levels_are_independent_of_input_order() {
    let a = box_at("A-level", Vec3::zero());
    let b = box_at("B-level", Vec3::new(6., 0., 4.));
    let s = session(vec![b.clone(), a.clone()]);
    let batch = build_batch(&s, &[1., 5.], 1.).unwrap();
    assert_eq!(
        batch.files,
        build_batch(&session(vec![a, b]), &[1., 5.], 1.)
            .unwrap()
            .files
    );
    let rows = batch.index["sheets"].as_array().unwrap();
    assert_eq!(rows.iter().filter(|v| v["status"] == "drawn").count(), 5);
    assert_eq!(rows.iter().filter(|v| v["status"] == "disjoint").count(), 2);
    assert_eq!(rows[3]["body_id"], "A-level");
    assert_eq!(rows[6]["body_id"], "B-level");
}
#[test]
fn sheet_batch_rejects_invalid_levels_and_coincident_faces() {
    let s = session(vec![box_at("single", Vec3::zero())]);
    for levels in [
        vec![],
        vec![1.; 17],
        vec![2., 1.],
        vec![1., 1.],
        vec![f64::NAN],
    ] {
        assert!(build_batch(&s, &levels, 1.).is_err());
    }
    assert!(build_batch(&s, &[1.], f64::INFINITY).is_err());
    assert!(build_batch(&s, &[0.], 1.).is_err());
}
#[test]
fn sheet_batch_never_drops_curved_occluder_or_snaps_an_oblique_frame() {
    let round = create_cylinder(
        BodyId("round".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
    )
    .unwrap();
    assert!(build_batch(&session(vec![round]), &[1.], 1.)
        .unwrap_err()
        .contains("curved"));
    let mut b = box_at("tilted", Vec3::zero());
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(0.6, 0.8, 0.),
        y_axis: Vec3::new(-0.8, 0.6, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    assert!(local_chart(&b, Plane::xy())
        .unwrap_err()
        .contains("cardinal"));
}

#[test]
fn sheet_batch_cli_requires_complete_geometry_before_publication_and_preserves_previous_bundle() {
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Scratch(std::env::temp_dir().join(format!("tomo-图纸-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir(&dir.0).unwrap();
    let input = dir.0.join("层.tomo");
    let output = dir.0.join("竣工图");
    let s = session(vec![box_at("main", Vec3::zero())]);
    std::fs::write(&input, s.export_checkpoint_json().unwrap()).unwrap();
    let args = |levels: &str, rev: u64| {
        vec![
            input.to_str().unwrap().into(),
            "--levels-m".into(),
            levels.into(),
            "--section-y-m".into(),
            "1".into(),
            "--out-dir".into(),
            output.to_str().unwrap().into(),
            "--expect-revision".into(),
            rev.to_string(),
        ]
    };
    assert!(run(&args("1,2", s.revision())).is_err());
    assert!(!output.exists());
    assert!(run(&args("1", s.revision() + 1)).is_err());
    assert!(!output.exists());
    let index = run(&args("1", s.revision())).unwrap();
    let bytes = std::fs::read(output.join("index.json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), index);
    assert!(run(&args("0.5", s.revision())).is_err());
    assert_eq!(std::fs::read(output.join("index.json")).unwrap(), bytes);
}

#[test]
fn sheet_batch_combined_plan_contains_both_placed_rooms_in_one_true_world_chart() {
    let a = box_at("west", Vec3::new(-8., 0., 0.));
    let b = box_at("east", Vec3::new(10., 0., 0.));
    let s = session(vec![a, b]);
    let batch = build_batch(&s, &[1., 4.], 1.).unwrap();
    let floor = &batch.index["floor_plans"][0];
    assert_eq!(floor["members"].as_array().unwrap().len(), 2);
    assert_eq!(floor["dxf"], "level-01-plan.dxf");
    assert_eq!(batch.index["floor_plans"][1]["status"], "disjoint");
    let d = tomo_cad::inspect_dxf(drawing(&batch, "level-01-plan.dxf")).unwrap();
    assert_eq!(d.units, CadUnits::Meters);
    assert_eq!(d.bounds.min, [-8., 0., 0.]);
    assert_eq!(d.bounds.max, [14., 3., 0.]);
    let mut west = 0;
    let mut east = 0;
    for e in d.entities {
        let tomo_cad::CadEntity::Line {
            start, end, layer, ..
        } = e
        else {
            panic!("expected exact line")
        };
        assert_eq!(layer, "Make2D_Visible");
        if start[0] <= -4. && end[0] <= -4. {
            west += 1;
        }
        if start[0] >= 10. && end[0] >= 10. {
            east += 1;
        }
    }
    assert_eq!((west, east), (4, 4));
    assert_eq!(
        drawing(&batch, "level-01-plan.svg")
            .matches("<line ")
            .count(),
        8
    );
}

#[test]
fn sheet_batch_combined_plan_keeps_inner_courtyard_contour_and_reuses_single_hit() {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let ring = |p: [[f64; 2]; 4]| {
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect()
    };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: ring([[0., 0.], [8., 0.], [8., 6.], [0., 6.]]),
        holes: vec![ring([[2., 2.], [2., 4.], [6., 4.], [6., 2.]])],
    };
    let court =
        create_extrude_profile(BodyId("court".into()), &profile, Vec3::new(0., 0., 4.), TOL)
            .unwrap();
    let side = box_at("side", Vec3::new(12., 0., 0.));
    let batch = build_batch(&session(vec![side, court]), &[1., 3.], 1.).unwrap();
    let d = tomo_cad::inspect_dxf(drawing(&batch, "level-01-plan.dxf")).unwrap();
    assert_eq!(d.entities.len(), 12);
    let in_hole = |p: [f64; 3]| (2. ..=6.).contains(&p[0]) && (2. ..=4.).contains(&p[1]);
    assert_eq!(d.entities.iter().filter(|e|matches!(e,tomo_cad::CadEntity::Line{start,end,..} if in_hole(*start) && in_hole(*end))).count(),4);
    let single = &batch.index["floor_plans"][1];
    assert_eq!(single["dxf"], single["members"][0]["dxf"]);
    assert_eq!(single["members"][0]["body_id"], "court");
}
