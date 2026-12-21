use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{primitives::create_box, BodyId, RigidPlacement};
const TRI: &[u8] = b"# independent vertices\nv 0 0 0\nv 2.5 0 0\nv 0 3 0\nf 2 3 1\n";
const LINE:&[u8]=b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n1000\n20\n2000\n30\n3000\n11\n4000\n21\n5000\n31\n6000\n0\nENDSEC\n0\nEOF\n";
const IFC: &[u8] =
    include_bytes!("../../tomo-cad/src/ifc4/fixtures/h1-independent-two-products.ifc");
fn body() -> BrepBodyV2 {
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0., 0., 0.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let inch = tomo_skp::METRES_PER_INCH;
    create_box(
        BodyId("calibration".into()),
        pose,
        4. * inch,
        8. * inch,
        2. * inch,
    )
    .unwrap()
}
fn step() -> String {
    write_step(&body(), StepSchema::Ap214).unwrap()
}
#[test]
fn obj_verified_triangles_and_winding_are_not_solids() {
    let (out, r) = convert_bytes("obj", "obj", TRI).unwrap();
    let mesh = SimpleObj::parse(utf8(&out).unwrap()).unwrap();
    assert_eq!(mesh.verts[1], [2.5, 0., 0.]);
    assert_eq!(mesh.faces, [[1, 2, 0]]);
    assert_eq!(r["imported"]["triangles"], 1);
    for to in ["step", "3dm", "ifc", "skp"] {
        let e = convert_bytes("obj", to, TRI).unwrap_err();
        assert_eq!(e["ok"], false);
        assert_eq!(e["imported"]["triangles"], 1);
    }
}
#[test]
fn obj_dxf_no_invented_units_and_same_face_winding() {
    let (out, _) = convert_bytes("obj", "dxf", TRI).unwrap();
    let drawing = tomo_cad::parse_dxf_str(utf8(&out).unwrap()).unwrap();
    assert_eq!(drawing.units, tomo_cad::CadUnits::Unitless);
    let [tomo_cad::CadEntity::Face3D {
        vertices,
        is_triangle: true,
        ..
    }] = drawing.entities.as_slice()
    else {
        panic!("not one triangle")
    };
    assert_eq!(
        *vertices,
        [[2.5, 0., 0.], [0., 3., 0.], [0., 0., 0.], [0., 0., 0.]]
    );
}
#[test]
fn sidecars_bad_coordinates_degeneracy_and_partial_index_sets_refuse() {
    for bad in [
        "mtllib 外部.mtl",
        "f -1 2 3",
        "f 1 2 4",
        "f 1 2 2",
        "f 1/1 2/2 3/3",
        "v NaN 1 2",
        "v 9 9 9",
        "f 1 2 3 1",
    ] {
        let mut src = TRI.to_vec();
        src.extend(bad.bytes());
        let e = convert_bytes("obj", "dxf", &src).unwrap_err();
        assert_eq!(e["schema"], "tomo.convert-report/1");
        assert!(e["refusals"].as_array().is_some_and(|v| v.len() == 1));
    }
}
#[test]
fn dxf_drawing_cold_keeps_architectural_tags_and_layer_text() {
    let fixture = include_str!("../../tomo-cad/tests/fixtures/k1/two-storey-openings.dxf");
    let (out, r) = convert_bytes("dxf", "dxf", fixture.as_bytes()).unwrap();
    assert_eq!(
        tomo_cad::DxfExchangeDrawing::parse(fixture).unwrap(),
        tomo_cad::DxfExchangeDrawing::parse(utf8(&out).unwrap()).unwrap()
    );
    assert_eq!(r["representation"], "native_exchange_records");
}
#[test]
fn millimetre_dxf_to_native_3dm_to_line_preserves_world_endpoints() {
    let (native, _) = convert_bytes("dxf", "3dm", LINE).unwrap();
    let (native_again, _) = convert_bytes("3dm", "3dm", &native).unwrap();
    let (obj, r) = convert_bytes("3dm", "obj", &native_again).unwrap();
    let parsed = SimpleObj::parse(utf8(&obj).unwrap()).unwrap();
    assert_eq!(parsed.lines, [[0, 1]]);
    assert_eq!(parsed.verts, [[1., 2., 3.], [4., 5., 6.]]);
    assert_eq!(r["representation"]["coordinate_unit"], "metre");
    let (dxf, _) = convert_bytes("3dm", "dxf", &native_again).unwrap();
    let (back, _) = convert_bytes("dxf", "obj", &dxf).unwrap();
    assert_eq!(obj, back);
}
#[test]
fn exact_dxf_requires_units_and_cannot_silently_approximate_conics() {
    let s = utf8(LINE).unwrap().replace("$INSUNITS", "$ABSENT");
    assert!(convert_bytes("dxf", "obj", s.as_bytes()).is_err());
    let s = utf8(LINE)
        .unwrap()
        .replace("LINE\n8", "CIRCLE\n8")
        .replace("11\n4000\n21\n5000\n31\n6000", "40\n20");
    assert!(convert_bytes("dxf", "obj", s.as_bytes()).is_err());
    let (native, _) = convert_bytes("dxf", "3dm", s.as_bytes()).unwrap();
    let (_, entities) = tomo_nurbs::io_3dm_v2::prepare_native_3dm_document(&native).unwrap();
    assert!(
        matches!(entities.as_slice(),[KernelEntityV2::Curve{curve:Curve3D::Circle{radius,..},..}] if *radius==0.02)
    );
}
#[test]
fn exact_step_reopens_and_derived_obj_faces_do_not_claim_exact_solid() {
    let s = step();
    let (out, r) = convert_bytes("stp", "step", s.as_bytes()).unwrap();
    assert_eq!(r["representation"], "exact_ap242_single_body");
    assert_eq!(read_step(utf8(&out).unwrap()).unwrap(), body());
    let (obj, r) = convert_bytes("step", "obj", &out).unwrap();
    assert_eq!(
        SimpleObj::parse(utf8(&obj).unwrap()).unwrap().faces.len(),
        12
    );
    assert_eq!(r["representation"]["kind"], "derived_display_mesh");
    assert!(r["omissions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["code"] == "display_only"));
    let (dxf, _) = convert_bytes("step", "dxf", &out).unwrap();
    assert_eq!(
        tomo_cad::parse_dxf_str(utf8(&dxf).unwrap())
            .unwrap()
            .entities
            .len(),
        12
    );
}
#[test]
fn exact_step_to_native_skp_and_cross_back_retain_geometry() {
    let (native, _) = convert_bytes("step", "skp", step().as_bytes()).unwrap();
    let (back, r) = convert_bytes("skp", "step", &native).unwrap();
    let b = read_step(utf8(&back).unwrap()).unwrap();
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    let m = tomo_nurbs::brep::v2::measure::measure(&b).unwrap();
    let expected = tomo_nurbs::brep::v2::measure::measure(&body()).unwrap();
    assert!((m.volume - expected.volume).abs() < 1e-14);
    assert_eq!(r["imported"]["bodies"], 1);
    let (again, _) = convert_bytes("skp", "skp", &native).unwrap();
    assert_eq!(
        convert_bytes("skp", "obj", &again).unwrap().1["representation"]["triangles"],
        12
    );
}
#[test]
fn ifc_authored_semantics_are_required_for_reexport() {
    // This independent fixture has separately useful geometry but does
    // not satisfy the strict semantic-relation profile. Do not drop its
    // unverified relationships to make a geometry-only export succeed.
    assert!(convert_bytes("ifc", "obj", IFC).is_err());
    let native = include_bytes!("../../tomo-cad/src/ifc4/fixtures/g4-native-cardinal-doorway.ifc");
    let (out, r) = convert_bytes("ifc", "ifc", native).unwrap();
    let cold = tomo_cad::ifc4::read_ifc4(utf8(&out).unwrap()).unwrap();
    assert_eq!(cold.model.occurrences.len(), 1);
    assert_eq!(r["imported"]["bodies"], 1);
    let (obj, r) = convert_bytes("ifc", "obj", native).unwrap();
    assert!(!SimpleObj::parse(utf8(&obj).unwrap())
        .unwrap()
        .faces
        .is_empty());
    assert!(r["omissions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["code"] == "ifc_semantics"));
}
#[test]
fn opaque_native_data_and_incorrect_format_do_not_publish() {
    let opaque = include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm");
    assert!(convert_bytes("3dm", "step", opaque).is_err());
    assert!(convert_bytes("3dm", "3dm", opaque).is_err());
    for f in ["obj", "dxf", "3dm", "ifc", "skp", "step"] {
        assert!(convert_bytes(f, f, b"wrong content").is_err());
    }
}

#[test]
fn report_path_publishes_once_and_never_replaces_an_existing_result() {
    let dir = std::env::temp_dir().join(format!("k3-convert-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _dir = Temp(dir.clone());
    let input = dir.join("三角.obj");
    let out = dir.join("新图.dxf");
    std::fs::write(&input, TRI).unwrap();
    let argv = [
        input.to_str().unwrap().to_owned(),
        out.to_str().unwrap().to_owned(),
        "--report-json".into(),
    ];
    let success = run(&argv);
    assert_eq!(success["ok"], true, "{success}");
    let before = std::fs::read(&out).unwrap();
    assert_eq!(
        before.len() as u64,
        success["output_bytes"].as_u64().unwrap()
    );
    let refused = run(&argv);
    assert_eq!(refused["ok"], false);
    assert_eq!(refused["refusals"][0]["code"], "publication");
    assert_eq!(std::fs::read(out).unwrap(), before);
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2);
}
