use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as Cmd},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step},
};

fn authored() -> Vec<(Family, u64, BrepBodyV2, serde_json::Value)> {
    let data: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/step_metric_line_shell.json",
    )))
    .unwrap();
    data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let family = match r["family"].as_str().unwrap() {
                "skew-l-offset" => Family::Offset,
                "skew-l-sleeve" => Family::Sleeve,
                "adjacent-affine-shell" => Family::Adjacent,
                _ => panic!("unexpected metric line shell witness"),
            };
            let index = r["index"].as_u64().unwrap();
            let mut s = KernelSessionV2::new("metric-line-shell").unwrap();
            let commands: Vec<Cmd> = serde_json::from_value(r["commands"].clone()).unwrap();
            for c in commands {
                s.execute(c).unwrap();
            }
            (
                family,
                index,
                s.body(&EntityIdV2("stock".into())).unwrap().clone(),
                r["expected"].clone(),
            )
        })
        .collect()
}

#[test]
fn authored_metric_line_shells_roundtrip_standard_step_without_losing_records() {
    let cases = authored();
    assert_eq!(cases.len(), 25);
    for (f, i, b, expect) in cases {
        f.certify(&b).unwrap_or_else(|e| panic!("{f:?} {i}: {e}"));
        let m = measure(&b).unwrap();
        let c: Vec3 = serde_json::from_value(expect["centroid"].clone()).unwrap();
        assert!((m.volume - expect["volume"].as_f64().unwrap()).abs() <= 1e-8);
        assert!((m.area - expect["area"].as_f64().unwrap()).abs() <= 2e-8);
        assert!(m.centroid.distance(c) <= 2e-8);
        let native = serde_json::to_vec(&b).unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text =
                write_step(&b, schema).unwrap_or_else(|e| panic!("{f:?} {i} {schema:?}: {e}"));
            assert!(text.contains("MANIFOLD_SOLID_BREP") && !text.contains("FACETED_BREP"));
            assert_eq!(
                text.matches("=FACE_BOUND(").count(),
                usize::from(f == Family::Sleeve)
            );
            let c = read_step(&text).unwrap();
            assert_eq!(
                serde_json::to_vec(&c).unwrap(),
                native,
                "{f:?} {i} {schema:?}"
            );
            assert_eq!(write_step(&c, schema).unwrap(), text);
        }
    }
}

#[test]
fn metric_archive_label_cannot_certify_wrong_owned_geometry() {
    for family in [Family::Offset, Family::Sleeve, Family::Adjacent] {
        let (_, _, mut body, _) = authored()
            .into_iter()
            .find(|(f, _, _, _)| *f == family)
            .unwrap();
        body.shells[0].id.0 = crate::brep::v2::extra_surface_ops::EXTRA_SRF_SOLID_SHELL.into();
        assert!(family.certify(&body).is_ok());
        let PCurve2D::Line { start, .. } = &mut body.coedges[0].pcurve else {
            panic!("actual line trim");
        };
        start[0] += 0.01;
        assert!(family.certify(&body).is_err());
    }
}
