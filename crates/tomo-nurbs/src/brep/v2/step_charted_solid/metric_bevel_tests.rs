use super::{certify, hint};
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    BrepBodyV2,
};

fn actual_cases() -> Vec<serde_json::Value> {
    let data: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/step_metric_slanted_bevel.json",
    )))
    .unwrap();
    serde_json::from_value(data["rows"].clone()).unwrap()
}

fn native_body(row: &serde_json::Value) -> BrepBodyV2 {
    let commands: Vec<Cmd> = serde_json::from_value(row["commands"].clone()).unwrap();
    let [stock, bevel] = commands.as_slice() else {
        panic!("one extrusion and its native bevel")
    };
    let Cmd::ChamferEdge { target, .. } = bevel else {
        panic!("one authored chamfer")
    };
    let id = EntityIdV2::from(&target.body);
    let mut session = KernelSessionV2::new("metric-bevel-step").unwrap();
    session.execute(stock.clone()).unwrap();
    session.execute(bevel.clone()).unwrap();
    session.body(&id).unwrap().clone()
}

#[test]
fn real_slanted_bevels_have_lossless_standard_step_in_both_schemas() {
    let cases = actual_cases();
    assert_eq!(cases.len(), 8);
    for row in cases {
        let source = native_body(&row);
        let i = row["index"].as_u64().unwrap();
        certify(&source).unwrap_or_else(|e| panic!("metric bevel {i}: {e}"));
        let m = measure(&source).unwrap();
        assert!((m.volume - row["expected"]["volume"].as_f64().unwrap()).abs() < 1e-8);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let bytes =
                write_step(&source, schema).unwrap_or_else(|e| panic!("{i} {schema:?}: {e}"));
            assert!(bytes.contains("MANIFOLD_SOLID_BREP") && bytes.contains("CLOSED_SHELL"));
            assert!(bytes.contains("TRIMMED_CURVE") && bytes.contains("PCURVE"));
            assert!(bytes.contains("SURFACE_CURVE") && !bytes.contains("TRIANGULATED_FACE_SET"));
            let restored = read_step(&bytes).unwrap_or_else(|e| panic!("{i} {schema:?}: {e}"));
            assert_eq!(
                restored, source,
                "{i} {schema:?}: lossless original owners/charts"
            );
            assert_eq!(write_step(&restored, schema).unwrap(), bytes);
        }
    }
}

#[test]
fn metric_bevel_certificate_rejects_disagreed_geometry_not_merely_a_label() {
    let body = native_body(&actual_cases()[1]);
    assert!(hint(&body));
    certify(&body).unwrap();

    let mut corrupt = body.clone();
    // Retain the same shape family and authored metadata but move an
    // actual kernel vertex well beyond the original owner tolerance.
    corrupt.vertices[1].position.x += 1e-5;
    assert!(hint(&corrupt));
    assert!(certify(&corrupt).is_err());

    let mut corrupt = body;
    let crate::brep::v2::PCurve2D::Line { start, .. } = &mut corrupt.coedges[1].pcurve else {
        panic!("expected real line pcurve")
    };
    start[0] += 1e-5;
    assert!(hint(&corrupt));
    assert!(certify(&corrupt).is_err());
}
