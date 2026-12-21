mod rhino;
mod skp;
use serde_json::{json, Value};
use tomo_cad::exact_curves::ExactDxfUnitPolicy;
use tomo_cad::exact_dxf_profile::{inspect_exact_dxf_geometry, read_exact_dxf_geometry};

fn result<T: serde::Serialize, E: std::fmt::Debug>(r: Result<T, E>) -> Value {
    match r {
        Ok(x) => json!({"ok":x}),
        Err(e) => json!({"error":format!("{e:?}")}),
    }
}
pub fn author_skp(variant: &str) -> Vec<u8> {
    skp::author(variant)
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw: &str) -> Vec<u8> {
    let input: Value = serde_json::from_str(raw).unwrap();
    let mut out = serde_json::Map::new();
    for rec in input.as_array().unwrap() {
        let name = rec["name"].as_str().unwrap();
        let bytes: Vec<u8> = serde_json::from_value(rec["bytes"].clone()).unwrap();
        let row = match rec["kind"].as_str().unwrap() {
            "3dm" => rhino::read(name, &bytes),
            "dxf" => {
                json!({"inspection":result(inspect_exact_dxf_geometry(&bytes,ExactDxfUnitPolicy::RequireInsunits)),"strict":result(read_exact_dxf_geometry(&bytes,ExactDxfUnitPolicy::RequireInsunits))})
            }
            "skp" => skp::read(name, &bytes),
            _ => panic!("unknown source kind"),
        };
        assert!(out.insert(name.to_string(), row).is_none());
    }
    for (unit, u) in [(2, "mm"), (4, "m")] {
        for (v, s) in [
            (tomo_nurbs::io_3dm_v2::Native3dmWriteVersion::V7, "7"),
            (tomo_nurbs::io_3dm_v2::Native3dmWriteVersion::V8, "8"),
        ] {
            out.insert(
                format!("tomo-authored-{u}-v{s}.3dm"),
                rhino::authored(unit, v),
            );
        }
    }
    serde_json::to_vec(&out).unwrap()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn native_skp_exports(input: &std::path::Path, out: &std::path::Path) -> Value {
    skp::native_exports(input, out)
}
