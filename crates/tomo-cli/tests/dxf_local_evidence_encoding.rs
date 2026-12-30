use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output},
};

const LINES: usize = 100_003;
const GBK_TEXT: &[u8] = &[0xbd, 0xa8, 0xd6, 0xfe]; // 建筑
const INVALID_TEXT: &[u8] = &[0x81, 0x20, 0xff];

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("tomo-dxf-mixed-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, command: &str, source: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(["kernel", command, source])
            .args(args)
            .output()
            .unwrap()
    }
    fn read(&self, command: &str, source: &str, args: &[&str]) -> Value {
        let result = self.run(command, source, args);
        assert!(
            result.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sha(raw: &[u8]) -> String {
    Sha256::digest(raw)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}
fn array(v: &Value) -> &[Value] {
    v.as_array().unwrap().as_slice()
}

fn modern_fixture(n: usize) -> Vec<u8> {
    let mut raw = b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$DWGCODEPAGE\n3\nANSI_936\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n".to_vec();
    for i in 0..n {
        // Genuine distinct, short, widely spaced native lines: no padding and
        // no dense false staircase candidate cluster.
        writeln!(
            raw,
            "0\nLINE\n5\n{:X}\n8\n0\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0",
            i + 256,
            10_000 * i,
            10_000 * i,
            10_000 * i + 1000,
            10_000 * i
        )
        .unwrap();
    }
    for (handle, text) in [("ABCDEF", GBK_TEXT), ("ABCDF0", INVALID_TEXT)] {
        writeln!(
            raw,
            "0\nTEXT\n5\n{handle}\n8\n0\n10\n0\n20\n20\n30\n0\n40\n100\n1"
        )
        .unwrap();
        raw.extend_from_slice(text);
        raw.push(b'\n');
    }
    raw.extend_from_slice(b"0\nENDSEC\n0\nEOF\n");
    raw
}

#[test]
fn modern_mixed_text_native_evidence_keeps_every_line_and_original_sha() {
    let scratch = Scratch::new();
    let raw = modern_fixture(LINES);
    let pin = sha(&raw);
    let started = std::time::Instant::now();
    fs::write(scratch.0.join("mixed.dxf"), &raw).unwrap();
    let response = scratch.read(
        "dxf-building-evidence",
        "mixed.dxf",
        &[
            "--out",
            "evidence.json",
            "--expect-source-sha256",
            &pin,
            "--include-ordinary-attributed",
        ],
    );
    assert_eq!(response["source"]["source_sha256"], pin);
    let report: Value =
        serde_json::from_slice(&fs::read(scratch.0.join("evidence.json")).unwrap()).unwrap();
    assert_eq!(report["source"]["source_sha256"], pin);
    assert_eq!(report["source"]["source_bytes"], raw.len());
    assert_eq!(report["source"]["uncertified_text_count"], 1);
    assert_eq!(report["source"]["legacy_decoded_text_count"], 1);
    assert_eq!(report["source"]["lossy_text_count"], 1);
    let evidence_labels = array(&report["report"]["labels"]);
    assert_eq!(evidence_labels.len(), 2);
    assert!(evidence_labels
        .iter()
        .any(|l| l["display_text"] == "建筑" && l["text_encoding"]["status"] == "legacy_decoded"));
    assert!(evidence_labels
        .iter()
        .any(|l| l["text_encoding"]["status"] == "lossy_replacement"));
    assert_eq!(report["report"]["source_curve_count"], LINES);
    assert_eq!(report["report"]["source_locator_count"], 2);
    let lines = array(&report["report"]["lines"]);
    assert_eq!(lines.len(), LINES);
    for (i, line) in lines.iter().enumerate() {
        assert_eq!(line["handle"], format!("{:X}", i + 256));
        let p = &line["endpoints_m"];
        let x = (i * 10_000) as f64 * 0.001;
        for (actual, expected) in [
            (p[0][0].as_f64().unwrap(), x),
            (p[0][1].as_f64().unwrap(), x),
            (p[1][0].as_f64().unwrap(), x + 1.0),
            (p[1][1].as_f64().unwrap(), x),
        ] {
            assert!((actual - expected).abs() < 1e-7);
        }
    }
    let page_result = scratch.read(
        "dxf-prepare-source-pages",
        "mixed.dxf",
        &[
            "--out",
            "pages",
            "--expect-source-sha256",
            &pin,
            "--include-ordinary-attributed",
        ],
    );
    assert_eq!(page_result["source_sha256"], pin);
    assert_eq!(page_result["curve_count"], LINES);
    let root = scratch.0.join("pages");
    let index_raw = fs::read(root.join("index.json")).unwrap();
    assert_eq!(page_result["index_sha256"], sha(&index_raw));
    let index: Value = serde_json::from_slice(&index_raw).unwrap();
    assert_eq!(index["source_sha256"], pin);
    assert_eq!(index["curve_count"], LINES);
    assert_eq!(index["uncertified_text_count"], 1);
    assert_eq!(index["legacy_decoded_text_count"], 1);
    assert_eq!(index["lossy_text_count"], 1);
    let read_page = |info: &Value| -> Value {
        let bytes = fs::read(root.join(info["relative_path"].as_str().unwrap())).unwrap();
        assert_eq!(info["sha256"], sha(&bytes));
        serde_json::from_slice(&bytes).unwrap()
    };
    let mut curves = 0;
    for p in array(&index["geometry_pages"]) {
        let page = read_page(p);
        curves += page["curve_page"]["returned"].as_u64().unwrap() as usize;
    }
    assert_eq!(curves, LINES);
    let mut locators = Vec::new();
    for p in array(&index["label_pages"]) {
        locators.extend_from_slice(array(&read_page(p)["rows"]));
    }
    assert_eq!(locators.len(), 2);
    let recovered = locators
        .iter()
        .find(|l| l["source"]["handle"] == "ABCDEF")
        .unwrap();
    let lossy = locators
        .iter()
        .find(|l| l["source"]["handle"] == "ABCDF0")
        .unwrap();
    assert_eq!(recovered["display_text"], "建筑");
    assert_eq!(recovered["text_encoding"]["source_encoding"], "GBK");
    assert_eq!(recovered["text_encoding"]["status"], "legacy_decoded");
    assert_eq!(recovered["text_encoding"]["uncertified"], false);
    assert_eq!(lossy["text_encoding"]["status"], "lossy_replacement");
    assert_eq!(lossy["text_encoding"]["uncertified"], true);
    assert!(lossy["display_text"].as_str().unwrap().contains('\u{fffd}'));
    assert_eq!(fs::read(scratch.0.join("mixed.dxf")).unwrap(), raw);
    assert_eq!(sha(&raw), pin);
    eprintln!(
        "P0_NATIVE_MIXED_DXF bytes={} sha256={} exact_lines={} label_repairs=2 elapsed_ms={}",
        raw.len(),
        pin,
        curves,
        started.elapsed().as_millis()
    );
}

#[test]
fn modern_mixed_text_evidence_does_not_relax_structural_or_strict_import() {
    let scratch = Scratch::new();
    let raw = modern_fixture(2);
    fs::write(scratch.0.join("mixed.dxf"), &raw).unwrap();
    let pin = sha(&raw);
    let architectural = scratch.read("dxf-architectural-evidence", "mixed.dxf", &[]);
    assert_eq!(architectural["source"]["source_sha256"], pin);
    assert_eq!(architectural["source"]["uncertified_text_count"], 1);
    let labels = array(&architectural["report"]["labels"]);
    assert_eq!(labels.len(), 2);
    assert!(labels
        .iter()
        .any(|l| l["text_encoding"]["uncertified"] == true));
    let locators = scratch.read("dxf-label-locators", "mixed.dxf", &[]);
    assert_eq!(locators["source_sha256"], pin);
    assert_eq!(locators["uncertified_text_count"], 1);
    assert_eq!(array(&locators["rows"]).len(), 2);
    for command in ["dxf-inspect-exact", "dxf-import-exact"] {
        let args: &[&str] = if command == "dxf-import-exact" {
            &["--checkpoint-out", "strict.json"]
        } else {
            &[]
        };
        let result = scratch.run(command, "mixed.dxf", args);
        assert!(!result.status.success(), "{command} must remain strict");
    }
    assert!(!scratch.0.join("strict.json").exists());
    for (name, needle, offset) in [
        ("invalid-number.dxf", b"10\n0\n20\n20".as_slice(), 3),
        ("invalid-token.dxf", b"0\nLINE\n5".as_slice(), 2),
    ] {
        let mut corrupt = raw.clone();
        let i = corrupt
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap()
            + offset;
        corrupt[i] = 0xff;
        fs::write(scratch.0.join(name), &corrupt).unwrap();
        let result = scratch.run("dxf-building-evidence", name, &[]);
        assert!(!result.status.success(), "{name} must not be recovered");
        assert_eq!(fs::read(scratch.0.join(name)).unwrap(), corrupt);
    }
}
