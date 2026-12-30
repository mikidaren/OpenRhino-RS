//! Real CLI acceptance, independent standard IFC source fixtures, and
//! structured errors from read-only inspection.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
const METRES: &str = include_str!("fixtures/generic-legacy-two-walls-openings.ifc");
const MILLIMETRES: &str = include_str!("fixtures/generic-legacy-two-walls-openings-mm.ifc");

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("tomo-ifc-lint-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn json(&self, name: &str, exit: i32) -> Value {
        let out = self.run(&["lint-ifc", name, "--json"]);
        assert_eq!(
            out.status.code(),
            Some(exit),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lint_ifc_inspects_real_legacy_metre_and_millimetre_models() {
    let d = Scratch::new();
    for (name, text, length_scale) in [("m.ifc", METRES, 1.0), ("mm.ifc", MILLIMETRES, 0.001)] {
        d.write(name, text);
        let report = d.json(name, 0);
        assert_eq!(report["status"], "verified");
        assert_eq!(report["schema"], "IFC2X3");
        assert_eq!(report["length_scale_m"], length_scale);
        let products = report["products"].as_array().unwrap();
        // At least six authored material products are verified; opening
        // cutters may also have individual geometry receipts.
        assert!(products.len() >= 6);
        assert!(
            products
                .iter()
                .filter(|p| p["geometry"]["volume_m3"].as_f64().is_some_and(|v| v > 0.))
                .count()
                >= 6
        );
        let walls: Vec<_> = products
            .iter()
            .filter(|p| p["class"] == "IFCWALLSTANDARDCASE")
            .collect();
        assert_eq!(walls.len(), 2);
        for wall in walls {
            assert!((wall["geometry"]["volume_m3"].as_f64().unwrap() - 2.4).abs() < 1e-8);
            assert_eq!(
                wall["geometry"]["volume_basis"],
                "native_material_after_openings"
            );
        }
        assert!(report["bbox_m"].is_array());
        let levels = report["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0]["world_origin_z_m"], 0.);
        assert_eq!(levels[0]["physical_body_count"], 6);
        assert!(levels[0]["bbox_m"].is_array());
        let out = d.run(&["lint-ifc", name]);
        assert!(out.status.success());
        let text_output = String::from_utf8(out.stdout).unwrap();
        assert!(text_output.contains("IFC lint: verified"));
        assert!(text_output.contains("Class counts:"));
        assert!(text_output.contains("Products:"));
        assert_eq!(fs::read_to_string(d.0.join(name)).unwrap(), text);
    }
}

#[test]
fn lint_ifc_reports_missing_length_unit_and_unreadable_input_as_json() {
    let d = Scratch::new();
    let no_unit = METRES.replace(
        "IFCUNITASSIGNMENT((#6,#7,#8,#9))",
        "IFCUNITASSIGNMENT((#7,#8,#9))",
    );
    assert_ne!(no_unit, METRES);
    d.write("no-unit.ifc", &no_unit);
    let report = d.json("no-unit.ifc", 1);
    assert_eq!(report["status"], "invalid");
    assert!(report["issues"].as_array().unwrap().iter().any(|issue| {
        issue["code"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("unit")
            || issue["message"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains("unit")
    }));
    d.write(
        "ifc4x3.ifc",
        &METRES.replace("FILE_SCHEMA(('IFC2X3'))", "FILE_SCHEMA(('IFC4X3'))"),
    );
    let report = d.json("ifc4x3.ifc", 1);
    assert_eq!(report["status"], "invalid");
    assert!(!report["issues"].as_array().unwrap().is_empty());
    let report = d.json("absent.ifc", 1);
    assert_eq!(report["status"], "invalid");
    assert_eq!(report["issues"][0]["code"], "input_read");
    assert_eq!(report["products"], serde_json::json!([]));
}

#[test]
fn independent_six_diagnostic_fixtures_report_actual_defect_rows() {
    let d = Scratch::new();
    let cases = [
        (
            "axis-only.ifc",
            include_str!("fixtures/ifc-lint/axis-only.ifc"),
            "missing_body",
            33,
        ),
        (
            "orphan-member.ifc",
            include_str!("fixtures/ifc-lint/orphan-member.ifc"),
            "orphan_member",
            76,
        ),
        (
            "bad-opening-relation.ifc",
            include_str!("fixtures/ifc-lint/bad-opening-relation.ifc"),
            "missing_reference",
            106,
        ),
        (
            "missing-length-unit.ifc",
            include_str!("fixtures/ifc-lint/missing-length-unit.ifc"),
            "missing_length_unit",
            9,
        ),
        (
            "unclosed-shell.ifc",
            include_str!("fixtures/ifc-lint/unclosed-shell.ifc"),
            "non_closed_body",
            33,
        ),
        (
            "placement-cycle.ifc",
            include_str!("fixtures/ifc-lint/placement-cycle.ifc"),
            "placement_cycle",
            22,
        ),
    ];
    for (name, source, code, row) in cases {
        d.write(name, source);
        let report = d.json(name, 1);
        assert_eq!(report["status"], "invalid");
        assert!(
            report["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["code"] == code
                    && (i["row"] == row
                        || (code == "placement_cycle"
                            && [22, 27, 32].contains(&i["row"].as_i64().unwrap_or_default())))),
            "{name}: {report}"
        );
        assert_eq!(fs::read_to_string(d.0.join(name)).unwrap(), source);
    }
}

// The standard factorized writer generates actual native planar B-Rep leaves
// with ordered world placements. No handcrafted lint receipt or mesh proxy.
use tomo_cad::ifc4::{
    Ifc4ElementClass, Ifc4Export, Ifc4FactorManifest, Ifc4LogicalOpening, Ifc4LogicalProduct,
    Ifc4Model, Ifc4Occurrence, Ifc4OccurrenceProfile, Ifc4ProfileBinding, Ifc4Project, Ifc4Spatial,
    Ifc4SpatialKind, compose_factorized_logical_exchange,
    compose_factorized_logical_exchange_with_openings, read_factorized_ifc_document,
    verify_logical_net_openings, write_ifc4_mixed,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{BodyId, BrepBodyV2, RigidPlacement, primitives::create_box};

fn uid(n: u64) -> String {
    format!("ca000000-0000-4000-8000-{n:012x}")
}

fn box_at_identity(id: &str, w: f64, d: f64, h: f64) -> BrepBodyV2 {
    create_box(
        BodyId(id.into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        w,
        d,
        h,
    )
    .unwrap()
}
fn translated(x: f64, y: f64, z: f64) -> Plane {
    Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    }
}
fn factorized_source(
    parts: &[(BrepBodyV2, Plane, Ifc4ElementClass)],
) -> (Ifc4Model, Ifc4Export, Ifc4FactorManifest) {
    let model = Ifc4Model {
        project: Ifc4Project {
            id: "project".into(),
            uuid: uid(1),
            name: "Synthetic native building".into(),
        },
        spatial: [
            ("site", "project", Ifc4SpatialKind::Site),
            ("building", "site", Ifc4SpatialKind::Building),
            ("storey", "building", Ifc4SpatialKind::Storey),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, parent, kind))| Ifc4Spatial {
            id: name.into(),
            uuid: uid(2 + 2 * i as u64),
            aggregation_uuid: uid(3 + 2 * i as u64),
            name: name.into(),
            parent_id: parent.into(),
            kind,
            world_frame: Plane::xy(),
        })
        .collect(),
        materials: vec![],
        assemblies: vec![],
        occurrences: parts
            .iter()
            .enumerate()
            .map(|(i, (body, _, class))| Ifc4Occurrence {
                body_id: body.id.clone(),
                uuid: uid(10 + i as u64),
                name: body.id.0.clone(),
                storey_id: "storey".into(),
                containment_uuid: uid(30 + i as u64),
                class: *class,
                predefined_type: None,
                object_type: None,
                layer: None,
                material: None,
                quantity: None,
            })
            .collect(),
    };
    let profiles = parts
        .iter()
        .map(|(body, _, _)| Ifc4ProfileBinding {
            body_id: body.id.clone(),
            profile: Ifc4OccurrenceProfile::PlanarFacets,
        })
        .collect::<Vec<_>>();
    let bodies = parts.iter().map(|(body, _, _)| body).collect::<Vec<_>>();
    let local = write_ifc4_mixed(&model, &bodies, &profiles, &[]).unwrap();
    let factors = parts
        .iter()
        .map(|(body, frame, _)| (body.id.clone(), vec![*frame]))
        .collect();
    (model, local, factors)
}
fn product<'a>(report: &'a Value, class: &str) -> &'a Value {
    report["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["class"] == class)
        .unwrap_or_else(|| panic!("missing {class} in {report}"))
}
fn volume(report: &Value, class: &str, expected: f64) {
    let row = product(report, class);
    let measured = row["geometry"]["volume_m3"]
        .as_f64()
        .unwrap_or_else(|| panic!("missing native volume: {row}"));
    assert!((measured - expected).abs() < 1e-9, "{row}");
}

#[test]
fn actual_factorized_multi_closed_parts_are_linted_as_one_world_product() {
    let d = Scratch::new();
    let parts = [
        (
            box_at_identity("wall-part-one", 1., 1., 1.),
            translated(0., 0., 0.),
            Ifc4ElementClass::CurtainWall,
        ),
        (
            box_at_identity("wall-part-two", 1., 1., 1.),
            translated(2., 0., 0.),
            Ifc4ElementClass::CurtainWall,
        ),
    ];
    let (model, local, factors) = factorized_source(&parts);
    let groups = [Ifc4LogicalProduct {
        uuid: uid(60),
        body_ids: parts.iter().map(|(b, _, _)| b.id.clone()).collect(),
    }];
    let (source, count) =
        compose_factorized_logical_exchange(&local, &model, &factors, &groups).unwrap();
    assert_eq!(count, 1);
    let cold = read_factorized_ifc_document(&source).unwrap();
    assert_eq!(cold.products.len(), 1);
    assert_eq!(cold.products[0].parts.len(), 2);
    d.write("multi-parts.ifc", &source);
    let report = d.json("multi-parts.ifc", 0);
    assert_eq!(report["status"], "verified", "{report}");
    assert_eq!(report["issues"], serde_json::json!([]));
    assert_eq!(report["products"].as_array().unwrap().len(), 1);
    volume(&report, "IFCCURTAINWALL", 2.);
    let row = product(&report, "IFCCURTAINWALL");
    assert_eq!(
        row["geometry"]["volume_basis"],
        "native_factorized_material_part_sum"
    );
    assert_eq!(
        row["geometry"]["bbox_m"],
        serde_json::json!([[0., 0., 0.], [3., 1., 1.]])
    );
    assert_eq!(row["geometry"]["native_part_count"], 2);
    assert_eq!(report["levels"][0]["physical_body_count"], 2);
    let human = d.run(&["lint-ifc", "multi-parts.ifc"]);
    assert!(human.status.success());
    assert!(String::from_utf8_lossy(&human.stdout).contains("IFC lint: verified"));
    assert_eq!(
        fs::read_to_string(d.0.join("multi-parts.ifc")).unwrap(),
        source
    );
    // Same actual mapped product with one damaged native shell cannot be
    // accepted just because multiple valid material parts were previously read.
    let broken = source.replacen("=IFCCLOSEDSHELL(", "=IFCOPENSHELL(", 1);
    assert_ne!(broken, source);
    d.write("mapped-open-shell.ifc", &broken);
    let failed = d.json("mapped-open-shell.ifc", 1);
    assert_eq!(failed["status"], "invalid", "{failed}");
    assert!(
        failed["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["code"] == "non_closed_body" && issue["severity"] == "invalid"),
        "{failed}"
    );
}

#[test]
fn actual_factorized_net_wall_and_opening_have_no_double_subtraction() {
    let d = Scratch::new();
    // Native gross envelope 4 × 0.25 × 3 = 3 m³. Its material
    // partitions contain left/right/lintel plus a .5 m³ actual void.
    // The represented host is already net 2.5 m³.
    let parts = [
        (
            box_at_identity("left", 1., 0.25, 3.),
            translated(0., 0., 0.),
            Ifc4ElementClass::Wall,
        ),
        (
            box_at_identity("right", 2., 0.25, 3.),
            translated(2., 0., 0.),
            Ifc4ElementClass::Wall,
        ),
        (
            box_at_identity("lintel", 1., 0.25, 1.),
            translated(1., 0., 2.),
            Ifc4ElementClass::Wall,
        ),
        (
            box_at_identity("door-cut", 1., 0.25, 2.),
            translated(1., 0., 0.),
            Ifc4ElementClass::BuildingElementProxy,
        ),
        (
            box_at_identity("door-fill", 0.75, 0.125, 1.75),
            translated(1.125, 0.0625, 0.125),
            Ifc4ElementClass::Door,
        ),
    ];
    let (model, local, factors) = factorized_source(&parts);
    let groups = [
        Ifc4LogicalProduct {
            uuid: uid(70),
            body_ids: parts[..3].iter().map(|(b, _, _)| b.id.clone()).collect(),
        },
        Ifc4LogicalProduct {
            uuid: uid(71),
            body_ids: vec![parts[4].0.id.clone()],
        },
    ];
    let openings = [Ifc4LogicalOpening {
        uuid: uid(72),
        cutter_body_id: parts[3].0.id.clone(),
        host_product_uuid: uid(70),
        void_relation_uuid: uid(73),
        filling_product_uuid: Some(uid(71)),
        fill_relation_uuid: Some(uid(74)),
    }];
    let bodies = parts.iter().map(|(body, _, _)| body).collect::<Vec<_>>();
    let proof = verify_logical_net_openings(&bodies, &factors, &groups, &openings).unwrap();
    assert_eq!(proof.len(), 1);
    assert_eq!(proof[0].actual_host_parts, 3);
    assert_eq!(proof[0].actual_cutters, 1);
    assert!(proof[0].raw_gross_partition_residual_m3.abs() < 1e-9);
    assert_eq!(proof[0].raw_pair_overlap_m3, 0.);
    let (source, count) = compose_factorized_logical_exchange_with_openings(
        &local, &model, &factors, &groups, &openings,
    )
    .unwrap();
    assert_eq!(count, 2);
    let cold = read_factorized_ifc_document(&source).unwrap();
    assert_eq!(cold.openings.len(), 1);
    assert_eq!(cold.opening_net_proofs[0].actual_host_parts, 3);
    d.write("actual-net-wall.ifc", &source);
    let report = d.json("actual-net-wall.ifc", 0);
    assert_eq!(report["status"], "verified", "{report}");
    assert_eq!(report["issues"], serde_json::json!([]));
    volume(&report, "IFCWALL", 2.5);
    volume(&report, "IFCOPENINGELEMENT", 0.5);
    volume(&report, "IFCDOOR", 0.1640625);
    let wall = product(&report, "IFCWALL");
    assert_eq!(
        wall["geometry"]["volume_basis"],
        "native_material_after_openings"
    );
    assert_eq!(
        wall["geometry"]["bbox_m"],
        serde_json::json!([[0., 0., 0.], [4., 0.25, 3.]])
    );
    assert_eq!(wall["geometry"]["native_part_count"], 3);
    assert_eq!(
        product(&report, "IFCOPENINGELEMENT")["geometry"]["native_part_count"],
        1
    );
    assert_eq!(
        product(&report, "IFCDOOR")["geometry"]["native_part_count"],
        1
    );
    assert_eq!(report["levels"][0]["physical_body_count"], 4);
    assert_eq!(
        fs::read_to_string(d.0.join("actual-net-wall.ifc")).unwrap(),
        source
    );

    // Reposition the actual cutter 125 mm into host material. Move the
    // filling with it so the filling still lies inside the opening; only
    // native material/void overlap invalidates the net certificate.
    let mut shifted = factors.clone();
    shifted.get_mut(&parts[3].0.id).unwrap()[0].origin.x += 0.125;
    shifted.get_mut(&parts[4].0.id).unwrap()[0].origin.x += 0.125;
    assert!(verify_logical_net_openings(&bodies, &shifted, &groups, &openings).is_err());
    let (wrong, _) = compose_factorized_logical_exchange_with_openings(
        &local, &model, &shifted, &groups, &openings,
    )
    .unwrap();
    assert!(read_factorized_ifc_document(&wrong).is_err());
    d.write("overlapping-net-wall.ifc", &wrong);
    let failed = d.json("overlapping-net-wall.ifc", 1);
    assert_eq!(failed["status"], "invalid", "{failed}");
    assert!(
        failed["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["code"] == "factorized_native_invalid"),
        "{failed}"
    );
    assert_eq!(
        fs::read_to_string(d.0.join("overlapping-net-wall.ifc")).unwrap(),
        wrong
    );
}
