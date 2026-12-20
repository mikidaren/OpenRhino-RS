use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{check_integrity, create_vff, VffCreateOptions};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement,
};
use tomo_skp::{
    export_skp_exact_body, import_skp_exact_bytes, inspect_skp_bytes, prepare_skp_exact_vff_batch,
    SkpImportOptions, METRES_PER_INCH,
};

fn native_box() -> BrepBodyV2 {
    let mut body = create_box(
        BodyId("source-body".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4. * METRES_PER_INCH,
        7. * METRES_PER_INCH,
        5. * METRES_PER_INCH,
    )
    .unwrap();
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(
            10. * METRES_PER_INCH,
            20. * METRES_PER_INCH,
            30. * METRES_PER_INCH,
        ),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    body
}

fn coordinates(body: &BrepBodyV2) -> Vec<[u64; 3]> {
    let mut rows: Vec<_> = body
        .vertices
        .iter()
        .map(|v| {
            [v.position.x, v.position.y, v.position.z]
                .map(|x| (if x == 0. { 0. } else { x }).to_bits())
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn native_vff_exact_export_cold_file_roundtrip_and_source_map() {
    let source = native_box();
    let bytes = export_skp_exact_body(&source).unwrap();
    // Independent file reopen, not reuse of the in-memory object.
    let path = std::env::temp_dir().join(format!("tomo-f1-vff-{}.skp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut file, &bytes).unwrap();
    file.sync_all().unwrap();
    drop(file);
    let reopened = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(reopened, bytes);
    assert!(check_integrity(&reopened).unwrap());
    assert!(inspect_skp_bytes(&reopened).unwrap().is_vff);
    let options = SkpImportOptions::default();
    let native = import_skp_exact_bytes(&reopened, &options).unwrap();
    assert!(native.diagnostics.is_empty());
    let occurrence = &native.root.instances[0];
    let definition = &native.definitions[&occurrence.definition];
    assert_eq!(
        (
            definition.vertices_in.len(),
            definition.edges.len(),
            definition.faces.len()
        ),
        (8, 12, 6)
    );
    assert!(definition
        .faces
        .values()
        .all(|f| f.loops.len() == 1 && f.loops[0].len() == 4));
    let plan = prepare_skp_exact_vff_batch("cold-file", &reopened, &options).unwrap();
    let restored = &plan.bodies[0];
    assert_eq!(restored.placement, source.placement);
    assert_eq!(coordinates(restored), coordinates(&source));
    validate(restored, 1e-9).unwrap();
    assert_eq!(plan.sources.len(), 1);
    let m1 = measure(&source).unwrap();
    let m2 = measure(restored).unwrap();
    assert!((m1.volume - m2.volume).abs() < 1e-15);
    assert!((m1.area - m2.area).abs() < 1e-15);
    assert!(m1.centroid.distance(m2.centroid) < 1e-14);
    // Original TOMO IDs are not claimed: SKP allocates its own source IDs.
    assert_ne!(restored.id, source.id);
    assert_eq!(plan.sources[0].vertices.len(), 8);
    assert_eq!(plan.sources[0].edges.len(), 12);
    assert_eq!(plan.sources[0].faces.len(), 6);
    assert!(plan.sources[0]
        .vertices
        .keys()
        .eq(definition.vertices_in.keys()));
    assert!(plan.sources[0].edges.keys().eq(definition.edges.keys()));
    assert!(plan.sources[0].faces.keys().eq(definition.faces.keys()));
    for (&native_id, tomo_id) in &plan.sources[0].vertices {
        let p = definition.vertices_m[&native_id];
        let actual = restored
            .vertices
            .iter()
            .find(|v| &v.id == tomo_id)
            .unwrap()
            .position;
        assert_eq!([actual.x, actual.y, actual.z], p);
    }
}

#[test]
fn native_vff_exact_export_is_generic_nonbox_convex_shell() {
    let mut writer = create_vff(VffCreateOptions::default()).unwrap();
    let mut d = writer
        .add_component_definition("tetra", &DefinitionOptions::default())
        .unwrap();
    let a = [0., 0., 0.];
    let b = [4., 0., 0.];
    let c = [0., 5., 0.];
    let z = [0., 0., 6.];
    for corners in [[a, c, b], [a, b, z], [a, z, c], [b, c, z]] {
        d.add_face(&corners, &FaceOptions::default()).unwrap();
    }
    let handle = d.close().unwrap();
    writer
        .add_instance(&handle, &InstanceOptions::default())
        .unwrap();
    let original = writer.to_bytes().unwrap();
    let options = SkpImportOptions::default();
    let initial = prepare_skp_exact_vff_batch("source", &original, &options).unwrap();
    let reencoded = export_skp_exact_body(&initial.bodies[0]).unwrap();
    let restored = prepare_skp_exact_vff_batch("target", &reencoded, &options).unwrap();
    let body = &restored.bodies[0];
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (4, 6, 4)
    );
    assert_eq!(coordinates(body), coordinates(&initial.bodies[0]));
    assert!((measure(body).unwrap().volume - 20. * METRES_PER_INCH.powi(3)).abs() < 1e-14);
}

#[test]
fn native_vff_exact_refuses_curve_off_lattice_and_invalid_pose() {
    let cylinder = create_cylinder(
        BodyId("analytic".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.,
        2.,
    )
    .unwrap();
    assert!(export_skp_exact_body(&cylinder).is_err());
    let non_lattice = create_box(
        BodyId("off-lattice".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.10001,
        0.2,
        0.3,
    )
    .unwrap();
    assert!(export_skp_exact_body(&non_lattice).is_err());
    let mut body = native_box();
    let angle = 0.5f64;
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(angle.cos(), angle.sin(), 0.),
        y_axis: Vec3::new(-angle.sin(), angle.cos(), 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    assert!(export_skp_exact_body(&body)
        .unwrap_err()
        .to_string()
        .contains("cardinal"));
}

#[test]
fn strict_native_vff_refuses_truncated_and_non_vff_bytes() {
    let bytes = export_skp_exact_body(&native_box()).unwrap();
    let opts = SkpImportOptions::default();
    assert!(prepare_skp_exact_vff_batch("test", &bytes[..70], &opts).is_err());
    assert!(prepare_skp_exact_vff_batch("test", b"SketchUp", &opts).is_err());
}
