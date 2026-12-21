use serde_json::{json, Value};
use tomo_cad::ifc4::*;
use tomo_nurbs::brep::v2::{command::EntityIdV2, measure, session::KernelSessionV2, BodyId};
fn frame(o: &mut Vec<u8>, k: &str, v: &[u8]) {
    for b in [k.as_bytes(), v] {
        o.extend((b.len() as u64).to_le_bytes());
        o.extend_from_slice(b)
    }
}
fn j(o: &mut Vec<u8>, k: &str, v: &impl serde::Serialize) {
    frame(o, k, &serde_json::to_vec(v).unwrap())
}
fn receipt(q: &Ifc4Import) -> Value {
    json!({"model":q.model,"bodies":q.bodies,"quantities":q.quantities,"kinds":q.geometry_kinds,
       "moments":q.bodies.iter().map(|b|{let m=measure::volume_centroid(b,1e-9).unwrap();json!({"volume":m.volume,"centroid":m.centroid})}).collect::<Vec<_>>(),
       "openings":q.openings.iter().map(|x|json!({"host":x.host_body_id,"gross":x.gross_body,"cutter":x.opening_body,"net":x.net_volume_m3})).collect::<Vec<_>>()})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw: &str) -> Vec<u8> {
    let input: Value = serde_json::from_str(raw).unwrap();
    let m = &input["mapping"];
    let s = KernelSessionV2::import_checkpoint_json(
        "i3-portable",
        input["checkpoint"].as_str().unwrap(),
    )
    .unwrap();
    let model: Ifc4Model = serde_json::from_value(m["mapping"].clone()).unwrap();
    let profiles: Vec<Ifc4ProfileBinding> = serde_json::from_value(m["profiles"].clone()).unwrap();
    let bodies = model
        .occurrences
        .iter()
        .map(|p| s.body(&EntityIdV2(p.body_id.0.clone())).unwrap())
        .collect::<Vec<_>>();
    let openings = m["openings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| Ifc4Opening {
            host_body_id: BodyId(p["host_body_id"].as_str().unwrap().into()),
            body: s
                .body(&EntityIdV2(p["opening_body_id"].as_str().unwrap().into()))
                .unwrap(),
            uuid: serde_json::from_value(p["uuid"].clone()).unwrap(),
            relation_uuid: serde_json::from_value(p["relation_uuid"].clone()).unwrap(),
            name: p["name"].as_str().unwrap().into(),
            predefined_type: serde_json::from_value(p["predefined_type"].clone()).unwrap(),
        })
        .collect::<Vec<_>>();
    let first = write_ifc4_mixed(&model, &bodies, &profiles, &openings).unwrap();
    let back = read_ifc4(&first.text).unwrap();
    assert_eq!((back.bodies.len(), back.openings.len()), (5, 1));
    let mut out = vec![];
    frame(&mut out, "first:ifc", first.text.as_bytes());
    j(&mut out, "first:read", &receipt(&back));
    let mut bodies = back.bodies.iter().collect::<Vec<_>>();
    for x in &back.openings {
        *bodies.iter_mut().find(|b| b.id == x.host_body_id).unwrap() = &x.gross_body;
    }
    let profiles = back
        .geometry_kinds
        .iter()
        .map(|(id, k)| Ifc4ProfileBinding {
            body_id: id.clone(),
            profile: match k {
                Ifc4GeometryKind::AdvancedBrep => Ifc4OccurrenceProfile::AdvancedBrep,
                Ifc4GeometryKind::FacetedBrep => Ifc4OccurrenceProfile::CardinalFacets,
                Ifc4GeometryKind::ExtrudedCircle | Ifc4GeometryKind::ExtrudedRectangle => {
                    Ifc4OccurrenceProfile::StrictDefault
                }
            },
        })
        .collect::<Vec<_>>();
    let openings = back
        .openings
        .iter()
        .map(|x| Ifc4Opening {
            host_body_id: x.host_body_id.clone(),
            body: &x.opening_body,
            uuid: x.opening_uuid.clone(),
            relation_uuid: x.relation_uuid.clone(),
            name: x.name.clone(),
            predefined_type: x.predefined_type,
        })
        .collect::<Vec<_>>();
    let re = write_ifc4_mixed(&back.model, &bodies, &profiles, &openings).unwrap();
    let reread = read_ifc4(&re.text).unwrap();
    frame(&mut out, "second:ifc", re.text.as_bytes());
    j(&mut out, "second:read", &receipt(&reread));
    out
}
