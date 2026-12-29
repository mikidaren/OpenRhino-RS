use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, process::Command};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-dxf-source-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Value {
        let o = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn digest(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn base64(s: &str) -> Vec<u8> {
    let lookup = |b| match b {
        b'A'..=b'Z' => b - b'A',
        b'a'..=b'z' => b - b'a' + 26,
        b'0'..=b'9' => b - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        b'=' => 0,
        _ => panic!("bad base64"),
    };
    let mut r = vec![];
    for p in s.as_bytes().chunks_exact(4) {
        let (a, b, c, d) = (lookup(p[0]), lookup(p[1]), lookup(p[2]), lookup(p[3]));
        r.push((a << 2) | (b >> 4));
        if p[2] != b'=' {
            r.push((b << 4) | (c >> 2));
        }
        if p[3] != b'=' {
            r.push((c << 6) | d);
        }
    }
    r
}
#[test]
fn actual_three_legacy_and_modern_sources_preserve_geometry_and_raw_bytes() {
    let d = Scratch::new();
    for (name, bytes, encoding) in [
        (
            "gbk",
            include_bytes!("fixtures/dxf-architecture/architecture-gbk.dxf").as_slice(),
            "GBK",
        ),
        (
            "cp1252",
            include_bytes!("fixtures/dxf-architecture/architecture-cp1252.dxf").as_slice(),
            "windows-1252",
        ),
        (
            "utf8",
            include_bytes!("fixtures/dxf-architecture/architecture-utf8.dxf").as_slice(),
            "UTF-8",
        ),
    ] {
        let file = format!("{name}.dxf");
        fs::write(d.0.join(&file), bytes).unwrap();
        let sha = digest(bytes);
        let r = d.run(&[
            "kernel",
            "dxf-architectural-evidence",
            &file,
            "--expect-source-sha256",
            &sha,
        ]);
        assert_eq!(r["source"]["source_sha256"], sha);
        assert_eq!(r["source"]["source_encoding"], encoding);
        assert_eq!(r["report"]["complete"], true);
        assert_eq!(r["report"]["lines"].as_array().unwrap().len(), 34);
        assert_eq!(r["report"]["labels"].as_array().unwrap().len(), 33);
        assert!(r["report"]["grid_crossings"].as_array().unwrap().len() >= 12);
        assert!(r["report"]["table_cells"].as_array().unwrap().len() >= 18);
        let out = format!("{name}.json");
        d.run(&[
            "kernel",
            "dxf-import-exact",
            &file,
            "--reviewed-partial-out",
            &out,
            "--with-source-evidence",
        ]);
        let b: Value = serde_json::from_slice(&fs::read(d.0.join(out)).unwrap()).unwrap();
        if name == "utf8" {
            assert_eq!(b["schema"], "tomo.dxf-reviewed-import/2");
            assert_eq!(b["source_utf8"].as_str().unwrap().as_bytes(), bytes);
        } else {
            assert_eq!(b["schema"], "tomo.dxf-reviewed-import/3");
            assert_eq!(base64(b["source_original_base64"].as_str().unwrap()), bytes);
            assert_eq!(b["source_sha256"], sha);
        }
        assert_eq!(fs::read(d.0.join(file)).unwrap(), bytes);
    }
}
#[test]
fn actual_millimetre_gap_extrudes_only_after_explicit_region() {
    let d = Scratch::new();
    let mut src="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nOutline\n70\n0\n62\n7\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n".to_owned();
    for (i, (a, b)) in [
        ((1000, 2000), (5000, 2000)),
        ((5000, 2001), (5000, 5000)),
        ((5000, 5000), (1000, 5000)),
        ((1000, 5000), (1000, 2000)),
    ]
    .into_iter()
    .enumerate()
    {
        src += &format!(
            "0\nLINE\n5\n{:X}\n8\nOutline\n10\n{}\n20\n{}\n30\n0\n11\n{}\n21\n{}\n31\n0\n",
            100 + i,
            a.0,
            a.1,
            b.0,
            b.1
        );
    }
    src += "0\nENDSEC\n0\nEOF\n";
    fs::write(d.0.join("loop.dxf"), &src).unwrap();
    let r = d.run(&[
        "kernel",
        "dxf-line-loops",
        "loop.dxf",
        "--tolerance-mm",
        "2",
    ]);
    assert_eq!(r["inspection_only"], true);
    assert_eq!(r["report"]["regions"].as_array().unwrap().len(), 1);
    let r = d.run(&[
        "kernel",
        "dxf-line-loops",
        "loop.dxf",
        "--tolerance-mm",
        "2",
        "--region",
        "0",
        "--height-m",
        "3",
        "--checkpoint-out",
        "region.json",
    ]);
    assert_eq!(r["inspection_only"], false);
    assert!(r["native"]["volume_m3"].as_f64().unwrap() > 35.99);
    assert!(d.0.join("region.json").is_file());
    assert_eq!(fs::read_to_string(d.0.join("loop.dxf")).unwrap(), src);
}
