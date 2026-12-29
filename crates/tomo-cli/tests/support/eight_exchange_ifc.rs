//! Independent IFC4 check for the shared eight-class native document.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    path::Path,
    process::Command,
};
use tomo_cad::ifc4::{ifc_guid, read_ifc_local_file, Ifc4ElementClass, Ifc4Model, IfcSourceSchema};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    measure::measure,
    session::KernelSessionV2,
    validate::validate,
    BrepBodyV2, ShellKind,
};

fn run(args: &[&OsStr]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "IFC {args:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn equal_measure(key: &str, quantity: &str, a: f64, b: f64) {
    assert!(
        a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-9 * a.abs().max(1.),
        "{key}: {quantity}: source {a}, cold {b}"
    );
}

fn euler(b: &BrepBodyV2) -> isize {
    // An annular face contributes 0 instead of 1. This invariant is
    // independent of how a faceted exporter subdivides planar charts.
    b.vertices.len() as isize - b.edges.len() as isize
        + b.faces.iter().map(|f| 1 - f.inner_loops.len() as isize).sum::<isize>()
}

pub fn verify(directory: &Path, checkpoint: &Path, manifest: &Path) {
    let original = fs::read_to_string(checkpoint).unwrap();
    let source = KernelSessionV2::import_checkpoint_json("eight-ifc-source", &original).unwrap();
    let mapping_text = fs::read_to_string(manifest).unwrap();
    let map: Value = serde_json::from_str(&mapping_text).unwrap();
    let expected: Ifc4Model = serde_json::from_value(map["mapping"].clone()).unwrap();
    assert_eq!(map["expected_revision"], source.revision());
    assert_eq!(map["openings"], serde_json::json!([]), "the source already contains net wall topology");
    assert_eq!(source.entities().count(), expected.occurrences.len());

    let output = directory.join("eight-class.ifc");
    let receipt = run(&[
        OsStr::new("ifc"), OsStr::new("export-model"), checkpoint.as_os_str(),
        OsStr::new("--mapping"), manifest.as_os_str(),
        OsStr::new("--out"), output.as_os_str(),
    ]);
    assert_eq!(receipt["complete_scene_export"], true);
    assert_eq!(receipt["opening_count"], 0);
    let occurrences = receipt["occurrences"].as_array().unwrap();
    assert_eq!(occurrences.len(), expected.occurrences.len());

    let lint = run(&[OsStr::new("lint-ifc"), output.as_os_str(), OsStr::new("--json")]);
    assert_eq!(lint["schema"], "IFC4");
    assert_eq!(lint["issues"], serde_json::json!([]), "IFC lint issues");
    assert_eq!(lint["status"], "verified");
    let products = lint["products"].as_array().unwrap().iter()
        .map(|v| (v["guid"].as_str().unwrap(), v)).collect::<BTreeMap<_, _>>();
    assert_eq!(products.len(), expected.occurrences.len() + expected.assemblies.len());

    let text = fs::read_to_string(output).unwrap();
    let (schema, cold, _) = read_ifc_local_file(&text).unwrap();
    assert_eq!(schema, IfcSourceSchema::Ifc4);
    assert!(cold.openings.is_empty());
    assert_eq!(cold.bodies.len(), expected.occurrences.len());
    assert_eq!(cold.model.occurrences.len(), expected.occurrences.len());
    assert_eq!(cold.model.assemblies.len(), expected.assemblies.len());

    let mut wall_holes_verified = 0;
    for p in &expected.occurrences {
        let guid = ifc_guid(&p.uuid).unwrap();
        let r = occurrences.iter().find(|r| r["source_body_id"] == p.body_id.0)
            .unwrap_or_else(|| panic!("missing source receipt {}", p.body_id.0));
        assert_eq!(r["global_id"], guid);
        let lint_product = products[guid.as_str()];
        assert_eq!(lint_product["name"], p.name);
        let row = cold.model.occurrences.iter().find(|r| r.uuid == p.uuid).unwrap();
        assert_eq!(row.name, p.name);
        assert_eq!(row.class, p.class);
        assert_eq!(
            row.layer.as_ref().map(|l| (&l.name, &l.identifier)),
            p.layer.as_ref().map(|l| (&l.name, &l.identifier))
        );
        if let Some(layer) = &p.layer {
            assert_eq!(r["layer_id"], layer.id);
            assert_eq!(r["layer_name"], layer.name);
        }
        assert_eq!(
            row.predefined_type.as_deref().unwrap_or("NOTDEFINED"),
            p.predefined_type.as_deref().unwrap_or("NOTDEFINED")
        );
        let original_body = source.body(&EntityIdV2(p.body_id.0.clone())).unwrap();
        let body = cold.bodies.iter().find(|b| b.id == row.body_id).unwrap();
        validate(body, 1e-9).unwrap();
        assert!(body.shells.iter().all(|s| s.kind != ShellKind::Open), "{}", p.name);
        let (a, b) = (measure(original_body).unwrap(), measure(body).unwrap());
        assert!(b.volume > 0., "{}", p.name);
        equal_measure(&p.name, "volume", a.volume, b.volume);
        equal_measure(&p.name, "area", a.area, b.area);
        equal_measure(&p.name, "independent lint volume", a.volume,
            lint_product["geometry"]["volume_m3"].as_f64().unwrap());
        for (quantity, a, b) in [
            ("min x", a.bounds.min.x, b.bounds.min.x), ("min y", a.bounds.min.y, b.bounds.min.y),
            ("min z", a.bounds.min.z, b.bounds.min.z), ("max x", a.bounds.max.x, b.bounds.max.x),
            ("max y", a.bounds.max.y, b.bounds.max.y), ("max z", a.bounds.max.z, b.bounds.max.z),
        ] {
            equal_measure(&p.name, quantity, a, b);
        }
        if p.class == Ifc4ElementClass::Wall {
            assert_eq!(original_body.shells.len(), 1);
            assert_eq!(body.shells.len(), 1);
            assert_eq!(euler(original_body), -2, "native wall has two through voids");
            assert_eq!(euler(body), -2, "cold IFC wall has two through voids");
            wall_holes_verified += 1;
        }
    }
    assert_eq!(wall_holes_verified, 1);

    let mut stairs_verified = 0;
    for a in &expected.assemblies {
        let cold_assembly = cold.model.assemblies.iter().find(|r| r.uuid == a.uuid).unwrap();
        assert_eq!(cold_assembly.class, a.class);
        assert_eq!(cold_assembly.name, a.name);
        assert_eq!(cold_assembly.containment_uuid, a.containment_uuid);
        assert_eq!(
            cold_assembly.predefined_type.as_deref().unwrap_or("NOTDEFINED"),
            a.predefined_type.as_deref().unwrap_or("NOTDEFINED")
        );
        assert_eq!(cold_assembly.aggregation_uuid, a.aggregation_uuid);
        assert_eq!(
            cold_assembly.member_uuids.iter().collect::<BTreeSet<_>>(),
            a.member_uuids.iter().collect::<BTreeSet<_>>()
        );
        let parent_guid = ifc_guid(&a.uuid).unwrap();
        let parent = products[parent_guid.as_str()];
        let child_rows = a.member_uuids.iter().map(|u| {
            let guid = ifc_guid(u).unwrap();
            products[guid.as_str()]["row"].as_u64().unwrap()
        }).collect::<BTreeSet<_>>();
        assert_eq!(
            parent["aggregate_members"].as_array().unwrap().iter()
                .map(|r| r.as_u64().unwrap()).collect::<BTreeSet<_>>(),
            child_rows
        );
        if a.class == Ifc4ElementClass::Stair {
            let children = cold.model.occurrences.iter()
                .filter(|p| a.member_uuids.contains(&p.uuid)).collect::<Vec<_>>();
            assert_eq!(children.len(), 3);
            assert_eq!(children.iter().filter(|p| p.class == Ifc4ElementClass::StairFlight).count(), 2);
            assert_eq!(children.iter().filter(|p| p.class == Ifc4ElementClass::Slab
                && p.predefined_type.as_deref() == Some("LANDING")).count(), 1);
            stairs_verified += 1;
        }
    }
    assert_eq!(stairs_verified, 1);
    assert_eq!(fs::read_to_string(checkpoint).unwrap(), original);
    assert_eq!(fs::read_to_string(manifest).unwrap(), mapping_text);
}
