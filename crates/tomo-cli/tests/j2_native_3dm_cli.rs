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
