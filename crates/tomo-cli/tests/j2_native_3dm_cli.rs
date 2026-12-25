//! Actual CLI, native archive and checkpoint proof. The positive source is
//! a newly authored synthetic document from previously verified typed test
//! records. The independent original archive's opaque data must refuse.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_nurbs::{
    brep::v2::{session::KernelSessionV2, session_document::DocumentGraphV2},
    io_3dm_v2::{prepare_native_3dm_document, write_native_3dm_document, Native3dmWriteVersion},
};
const SOURCE: &[u8] =
    include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm");
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-j2-3dm-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn bytes(&self, p: &str) -> Vec<u8> {
        fs::read(self.0.join(p)).unwrap()
    }
    fn write(&self, p: &str, b: &[u8]) {
        fs::write(self.0.join(p), b).unwrap();
    }
    fn exists(&self, p: &str) -> bool {
        self.0.join(p).exists()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
#[test]
fn native_3dm_cli_cold_graph_roundtrip_and_atomic_refusals() {
    let tmp = Scratch::new();
    let (source, entities) = prepare_native_3dm_document(SOURCE).unwrap();
    assert!(!source.source_omissions.is_empty());
    let mut original = KernelSessionV2::new("original-opaque-fixture").unwrap();
    original
        .import_document_atomic_at(0, source.clone(), entities.clone())
        .unwrap();
    tmp.write("opaque.3dm", SOURCE);
    tmp.write(
        "opaque.json",
        original.export_checkpoint_json().unwrap().as_bytes(),
    );
    assert!(!tmp
        .run(&[
            "kernel",
            "3dm-import",
            "opaque.3dm",
            "--checkpoint-out",
            "no.json"
        ])
        .status
        .success());
    assert!(!tmp.exists("no.json"));
    assert!(!tmp
        .run(&[
            "kernel",
            "3dm-export",
            "opaque.json",
            "--version",
            "8",
            "--expect-revision",
            "1",
            "--out",
            "no.3dm"
        ])
        .status
        .success());
    assert!(!tmp.exists("no.3dm"));

    // Explicitly author a NEW document with the admitted typed records.
    // Do not mutate the original imported checkpoint or assert native
    // opaque-record preservation.
    let graph = DocumentGraphV2 {
        schema: source.schema,
        unit_system: source.unit_system,
        metres_per_unit: source.metres_per_unit,
        source_omissions: vec![],
        layers: source.layers.clone(),
        materials: source.materials.clone(),
        groups: source.groups.clone(),
        definitions: source.definitions.clone(),
        objects: source.objects.clone(),
        instances: source.instances.clone(),
    };
    assert!(
        !graph.layers.is_empty() && !graph.definitions.is_empty() && !graph.instances.is_empty()
    );
    let mut authored = KernelSessionV2::new("authored-native-test").unwrap();
    authored
        .import_document_atomic_at(0, graph, entities)
        .unwrap();
    for (version, tag) in [
        (Native3dmWriteVersion::V7, "7"),
        (Native3dmWriteVersion::V8, "8"),
    ] {
        let name = format!("authored-{tag}.3dm");
        let cp = format!("cold-{tag}.json");
        let out = format!("out-{tag}.3dm");
        let bytes = write_native_3dm_document(&authored, version).unwrap();
        tmp.write(&name, &bytes);
        let receipt = ok(tmp.run(&["kernel", "3dm-import", &name, "--checkpoint-out", &cp]));
        assert_eq!(receipt["revision"], 1);
        assert_eq!(receipt["approximation"], false);
        assert_eq!(receipt["lossless_archive"], false);
        let source_graph = authored.document_graph().unwrap();
        assert_eq!(
            receipt["document"]["instances"],
            source_graph.instances.len()
        );
        let cp_raw = tmp.bytes(&cp);
        let cold = KernelSessionV2::import_checkpoint_json(
            "cli-test-cold",
            std::str::from_utf8(&cp_raw).unwrap(),
        )
        .unwrap();
        let actual = cold.document_graph().unwrap();
        let mut expected = source_graph.clone();
        expected.source_omissions = actual.source_omissions.clone();
        assert_eq!(actual, &expected);
        assert!(cold.entities().eq(authored.entities()));
        assert_eq!(cold.history_depths(), (1, 0));
        assert_eq!(actual.source_omissions.len(), 1);
        assert_eq!(
            (
                actual.source_omissions[0].type_code,
                actual.source_omissions[0].byte_length
            ),
            (0x10000026, 12)
        );
        let export = ok(tmp.run(&[
            "kernel",
            "3dm-export",
            &cp,
            "--version",
            tag,
            "--expect-revision",
            "1",
            "--out",
            &out,
        ]));
        assert_eq!(export["version"], tag.parse::<u64>().unwrap());
        assert_eq!(tmp.bytes(&out), bytes);
        // Existing files are not overwritten; failed revision is atomic.
        assert!(!tmp
            .run(&["kernel", "3dm-import", &name, "--checkpoint-out", &cp])
            .status
            .success());
        assert_eq!(tmp.bytes(&cp), cp_raw);
        assert!(!tmp
            .run(&[
                "kernel",
                "3dm-export",
                &cp,
                "--version",
                tag,
                "--expect-revision",
                "1",
                "--out",
                &out
            ])
            .status
            .success());
        assert_eq!(tmp.bytes(&out), bytes);
        assert!(!tmp
            .run(&[
                "kernel",
                "3dm-export",
                &cp,
                "--version",
                tag,
                "--expect-revision",
                "0",
                "--out",
                "wrong.3dm"
            ])
            .status
            .success());
        assert!(!tmp.exists("wrong.3dm"));
        tmp.write("truncated.3dm", &bytes[..bytes.len() / 2]);
        assert!(!tmp
            .run(&[
                "kernel",
                "3dm-import",
                "truncated.3dm",
                "--checkpoint-out",
                "truncated.json"
            ])
            .status
            .success());
        assert!(!tmp.exists("truncated.json"));
    }
}

#[test]
fn standard_userstrings_cli_refuses_unknown_options_and_nonarchive_inputs() {
    let s = Scratch::new();
    s.write("not.3dm", b"not a native archive");
    assert!(!s
        .run(&["kernel", "3dm-standard-userstrings", "not.3dm"])
        .status
        .success());
    assert!(!s
        .run(&[
            "kernel",
            "3dm-standard-userstrings",
            "not.3dm",
            "--out",
            "attempt.3dm"
        ])
        .status
        .success());
    assert!(!s.exists("attempt.3dm"));
    assert_eq!(s.bytes("not.3dm"), b"not a native archive");
}
#[test]
#[ignore = "operator-pinned independent public synthetic V7/V8 fixture directory"]
fn independently_authored_standard_userstrings_cli_has_no_text_or_write() {
    let dir = std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("fixture directory");
    let s = Scratch::new();
    for version in [7, 8] {
        for owner in ["layer", "attributes", "geometry"] {
            let data =
                fs::read(PathBuf::from(&dir).join(format!("v{version}-{owner}.3dm"))).unwrap();
            s.write("input.3dm", &data);
            let result = s.run(&["kernel", "3dm-standard-userstrings", "input.3dm"]);
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let text = String::from_utf8(result.stdout).unwrap();
            assert!(!text.contains("tomo.compat.") && !text.contains("café"));
            let j: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(j["inspection_only"], true);
            assert_eq!(j["native_import_verified"], false);
            assert_eq!(j["write_authorized"], false);
            assert_eq!(j["report"]["lists"].as_array().unwrap().len(), 1);
            assert_eq!(j["report"]["lists"][0]["entry_count"], 1);
            let attempt = s.run(&[
                "kernel",
                "3dm-import",
                "input.3dm",
                "--checkpoint-out",
                "refused.json",
            ]);
            assert!(!attempt.status.success());
            assert!(!s.exists("refused.json"));
            assert_eq!(s.bytes("input.3dm"), data);
        }
    }
}

#[test]
fn table_coverage_cli_is_read_only_and_rejects_unknown_options() {
    let s = Scratch::new();
    s.write("not.3dm", b"not a native archive");
    assert!(!s
        .run(&["kernel", "3dm-table-coverage", "not.3dm"])
        .status
        .success());
    assert!(!s
        .run(&[
            "kernel",
            "3dm-table-coverage",
            "not.3dm",
            "--out",
            "attempt.3dm"
        ])
        .status
        .success());
    assert!(!s.exists("attempt.3dm"));
}

#[test]
#[ignore = "requires independent synthetic McNeel V7/V8 controls"]
fn independently_authored_table_coverage_cli_reports_nonempty_unrepresented_settings() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("fixture directory"),
    );
    for version in [7, 8] {
        let source = std::fs::read(dir.join(format!("v{version}-control.3dm"))).unwrap();
        let s = Scratch::new();
        s.write("input.3dm", &source);
        let result = s.run(&["kernel", "3dm-table-coverage", "input.3dm"]);
        assert!(result.status.success());
        let d: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(d["inspection_only"], true);
        assert_eq!(d["native_import_verified"], false);
        assert_eq!(d["write_authorized"], false);
        let tables = d["report"]["focus_tables"].as_array().unwrap();
        let settings = tables
            .iter()
            .find(|t| t["type_code"] == 0x10000015)
            .unwrap();
        assert_eq!(settings["empty"], false);
        assert!(settings["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["coverage"] == "unrepresented"));
        assert_eq!(s.bytes("input.3dm"), source);
        assert!(!s.exists("checkpoint.json"));
    }
}

#[test]
fn reference_view_summary_cli_rejects_malformed_or_output() {
    let s = Scratch::new();
    s.write("not.3dm", b"not archive");
    assert!(!s
        .run(&["kernel", "3dm-reference-view-summary", "not.3dm"])
        .status
        .success());
    assert!(!s
        .run(&[
            "kernel",
            "3dm-reference-view-summary",
            "not.3dm",
            "--out",
            "attempt.3dm"
        ])
        .status
        .success());
    assert!(!s.exists("attempt.3dm"));
}

#[test]
#[ignore = "requires independently authored public fixture archives"]
fn independently_authored_reference_view_summary_counts_only_actual_attribute_owners() {
    let line = std::path::PathBuf::from(
        std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("Line fixture directory"),
    );
    let other = std::path::PathBuf::from(
        std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR")
            .expect("Other geometry fixture directory"),
    );
    for v in [7, 8] {
        for (source, expected) in [
            (line.join(format!("v{v}-attributes.3dm")), "line"),
            (
                other.join(format!("PolylineCurve-v{v}-attributes.3dm")),
                "open_polyline",
            ),
            (
                other.join(format!("NurbsSurface-v{v}-attributes.3dm")),
                "polynomial_nurbs_surface",
            ),
        ] {
            let original = std::fs::read(source).unwrap();
            let s = Scratch::new();
            s.write("input.3dm", &original);
            let r = s.run(&["kernel", "3dm-reference-view-summary", "input.3dm"]);
            assert!(r.status.success());
            let d: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
            assert_eq!(d["observed_owner_count"], 1);
            assert_eq!(d["view_counts"][expected], 1);
            assert_eq!(d["inspection_only"], true);
            assert_eq!(d["native_import_verified"], false);
            assert_eq!(d["project_coordinates_verified"], false);
            assert_eq!(d["write_authorized"], false);
            assert!(d["refused_counts"].as_object().unwrap().is_empty());
            assert!(!String::from_utf8_lossy(&r.stdout).contains("tomo.sample"));
            assert_eq!(s.bytes("input.3dm"), original);
        }
    }
}

// Independent McNeel rhino3dm 8.4.0, self-authored five box BReps,
// V80 archive with ordinary Properties/Settings and an RDK document table.
const WINDOW: &[u8] =
    include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/fam1_fixed_window_rhino8.3dm");

#[test]
fn reviewed_rhino8_reference_retains_original_and_cold_exact_breps() {
    use tomo_nurbs::brep::v2::{
        measure::volume_centroid,
        session_document::{DocumentGeometryV2, DocumentMaterialSourceV2},
        spatial_bounds::body_bounds,
        validate::validate,
    };
    let tmp = Scratch::new();
    tmp.write("window.3dm", WINDOW);
    let strict = tmp.run(&[
        "kernel",
        "3dm-import",
        "window.3dm",
        "--checkpoint-out",
        "strict.json",
    ]);
    assert!(!strict.status.success());
    assert!(!tmp.exists("strict.json"));
    let args = [
        "kernel",
        "3dm-import",
        "window.3dm",
        "--reviewed-reference-out",
        "reference",
    ];
    let receipt = ok(tmp.run(&args));
    assert_eq!(receipt["schema"], "tomo.native-3dm-geometry-reference/1");
    assert_eq!(receipt["original_source_retained"], true);
    assert_eq!(receipt["metadata_reconstructed"], false);
    assert_eq!(receipt["lossless_archive"], false);
    assert_eq!(receipt["approximation"], false);
    assert_eq!(
        receipt,
        serde_json::from_slice::<Value>(&tmp.bytes("reference/index.json")).unwrap()
    );
    assert_eq!(tmp.bytes("reference/original.3dm"), WINDOW);
    assert_eq!(tmp.bytes("window.3dm"), WINDOW);
    let cp = tmp.bytes("reference/checkpoint.json");
    let cold =
        KernelSessionV2::import_checkpoint_json("cold-ref", std::str::from_utf8(&cp).unwrap())
            .unwrap();
    assert_eq!(cold.revision(), 1);
    assert_eq!(cold.history_depths(), (1, 0));
    assert_eq!(cold.export_checkpoint_json().unwrap().as_bytes(), cp);
    let graph = cold.document_graph().unwrap();
    assert_eq!(graph.unit_system, 2);
    assert_eq!(graph.metres_per_unit, 0.001);
    assert_eq!(
        (
            graph.layers.len(),
            graph.materials.len(),
            graph.objects.len(),
            graph.instances.len()
        ),
        (2, 2, 5, 0)
    );
    assert_eq!(cold.entities().count(), 5);
    assert!(graph
        .source_omissions
        .iter()
        .any(|row| row.type_code == 0x10000017));
    assert!(graph
        .source_omissions
        .iter()
        .any(|row| row.type_code == 0x10000015));
    let expected = [
        (
            "frame-left",
            "c9178fd7-47ce-d54a-81da-c05a2c5e841b",
            [0., 0., 0.],
            [0.05, 0.1, 1.5],
            "frame",
        ),
        (
            "frame-right",
            "74653aee-3889-904a-a4ff-72e9d055ed13",
            [1.15, 0., 0.],
            [1.2, 0.1, 1.5],
            "frame",
        ),
        (
            "frame-bottom",
            "5d2a7767-4737-cb41-a597-f7f597288c5f",
            [0.05, 0., 0.],
            [1.15, 0.1, 0.05],
            "frame",
        ),
        (
            "frame-top",
            "b13a1c8e-702c-1643-bb46-b6cf84447ce9",
            [0.05, 0., 1.45],
            [1.15, 0.1, 1.5],
            "frame",
        ),
        (
            "glass",
            "d7b3d895-7f40-814d-9457-ca2eaf874c9e",
            [0.05, 0.038, 0.05],
            [1.15, 0.062, 1.45],
            "glass",
        ),
    ];
    let mut volume = 0.;
    for (name, uuid, min, max, role) in expected {
        let object = graph.objects.iter().find(|o| o.name == name).unwrap();
        assert_eq!(object.id.0, uuid);
        assert_eq!(object.material_source, DocumentMaterialSourceV2::Object);
        assert_eq!(
            graph
                .layers
                .iter()
                .find(|l| l.id == object.layer)
                .unwrap()
                .name,
            role
        );
        let material = graph
            .materials
            .iter()
            .find(|m| Some(&m.id) == object.material.as_ref())
            .unwrap();
        assert_eq!(material.name, role);
        assert_eq!(
            &material.diffuse[..3],
            if role == "frame" {
                &[100, 105, 110]
            } else {
                &[110, 170, 200]
            }
        );
        let DocumentGeometryV2::SessionEntity { id } = &object.geometry else {
            panic!("unexpected definition")
        };
        let body = cold.body(id).unwrap();
        validate(body, 1e-8).unwrap();
        assert_eq!(
            (
                body.vertices.len(),
                body.edges.len(),
                body.faces.len(),
                body.shells.len()
            ),
            (8, 12, 6, 1)
        );
        let b = body_bounds(body).unwrap();
        for i in 0..3 {
            assert!((b.min[i] - min[i]).abs() < 1e-9, "{name} minimum");
            assert!((b.max[i] - max[i]).abs() < 1e-9, "{name} maximum");
        }
        let actual = volume_centroid(body, 1e-8).unwrap().volume;
        let expected: f64 = (0..3).map(|i| max[i] - min[i]).product();
        assert!((actual - expected).abs() < 1e-9, "{name} volume");
        volume += actual;
    }
    assert!((volume - 0.06296).abs() < 1e-9);
    assert!(!tmp.run(&args).status.success());
    assert_eq!(tmp.bytes("reference/checkpoint.json"), cp);
    assert!(!tmp
        .run(&[
            "kernel",
            "3dm-export",
            "reference/checkpoint.json",
            "--version",
            "8",
            "--expect-revision",
            "1",
            "--out",
            "lossless.3dm"
        ])
        .status
        .success());
    assert!(!tmp.exists("lossless.3dm"));
    // Same valid geometry archive, but the plugin identity is not RDK.
    // The native mapper inventories opaque ancillary data; reviewed mode
    // must refuse the unknown plugin rather than silently admitting it.
    let mut unknown = WINDOW.to_vec();
    let rdk = [
        0x58, 0x2d, 0x59, 0x16, 0x2f, 0x4a, 0x1d, 0x40, 0xbf, 0x5e, 0x3b, 0x87, 0x74, 0x1c, 0x1b,
        0x1b,
    ];
    let found: Vec<_> = unknown
        .windows(16)
        .enumerate()
        .filter_map(|(i, b)| (b == rdk).then_some(i))
        .collect();
    assert_eq!(found.len(), 1);
    let offset = found[0];
    unknown[offset] ^= 1;
    // Recompute the identity's direct-field CRC (UUID bytes only), leaving
    // the opaque nested producer record and geometry byte-for-byte unchanged.
    let mut crc = u32::MAX;
    for &byte in &unknown[offset..offset + 16] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((0u32.wrapping_sub(crc & 1)) & 0xedb88320);
        }
    }
    let size = u64::from_le_bytes(unknown[offset - 8..offset].try_into().unwrap()) as usize;
    unknown[offset + size - 4..offset + size].copy_from_slice(&(!crc).to_le_bytes());
    assert!(prepare_native_3dm_document(&unknown).is_ok());
    tmp.write("unknown.3dm", &unknown);
    let reject = tmp.run(&[
        "kernel",
        "3dm-import",
        "unknown.3dm",
        "--reviewed-reference-out",
        "unknown-ref",
    ]);
    assert!(!reject.status.success());
    assert!(String::from_utf8_lossy(&reject.stderr).contains("unknown user/plugin table"));
    assert!(!tmp.exists("unknown-ref"));
}
