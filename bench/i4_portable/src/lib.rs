use serde_json::{json, Value};
use tomo_cad::{
    exact_drafting_export::{export_exact_section_dxf_query, export_exact_section_svg_query},
    model::CadUnits,
};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    section_v2::{
        background::section_background,
        hatch::{hatch_query, HatchDirection, HatchQuery, HatchSpec},
        section_body,
    },
    session::KernelSessionV2,
};
fn frame(o: &mut Vec<u8>, k: &str, v: &[u8]) {
    for b in [k.as_bytes(), v] {
        o.extend((b.len() as u64).to_le_bytes());
        o.extend_from_slice(b)
    }
}
fn j(o: &mut Vec<u8>, k: &str, v: &impl serde::Serialize) {
    frame(o, k, &serde_json::to_vec(v).unwrap())
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(input: &str) -> Vec<u8> {
    let inputs: Vec<Value> = serde_json::from_str(input).unwrap();
    let mut out = vec![];
    for c in inputs {
        let name = c["name"].as_str().unwrap();
        let source = c["checkpoint"].as_str().unwrap();
        let ss = KernelSessionV2::import_checkpoint_json("i4-portable", source).unwrap();
        let b = ss
            .body(&EntityIdV2(c["body"].as_str().unwrap().into()))
            .unwrap();
        let p: Plane = serde_json::from_value(c["plane"].clone()).unwrap();
        let s = section_body(b, p, 1e-9).unwrap();
        let h = c.get("hatch").map(|h| {
            let spacing_m = h["spacing_m"].as_f64().unwrap();
            let phase_m = h["phase_m"].as_f64().unwrap();
            if let Some(d) = h.get("direction") {
                HatchQuery::Direction(HatchDirection {
                    spacing_m,
                    phase_m,
                    direction: serde_json::from_value(d.clone()).unwrap(),
                    cross: false,
                })
            } else {
                HatchQuery::Cardinal(HatchSpec {
                    spacing_m,
                    phase_m,
                    angle_deg: 0,
                    cross: false,
                })
            }
        });
        let strokes = h.map(|q| hatch_query(&s, q).unwrap());
        let bg = if c["background"] == true {
            let bodies = ss
                .entities()
                .map(|(_, e)| match e {
                    KernelEntityV2::Body { body } => body.clone(),
                    _ => panic!("source curve"),
                })
                .collect::<Vec<_>>();
            Some(section_background(&bodies, &s, 1e-9).unwrap())
        } else {
            None
        };
        j(
            &mut out,
            &format!("{name}:receipt"),
            &json!({"section":s,"strokes":strokes,"background":bg.as_ref().map(|s|s.receipt())}),
        );
        for f in c["formats"].as_array().unwrap() {
            let f = f.as_str().unwrap();
            let raw = match f {
                "svg" => export_exact_section_svg_query(&s, h, bg.as_ref()).unwrap(),
                "dxf" => {
                    export_exact_section_dxf_query(&s, h, CadUnits::Meters, bg.as_ref()).unwrap()
                }
                _ => panic!("unexpected format"),
            };
            frame(&mut out, &format!("{name}:{f}"), raw.as_bytes());
        }
    }
    out
}
