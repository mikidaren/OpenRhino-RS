//! Unit-aware presentation of the shared native workbench quantity report.
//! Existing takeoff/BOQ SI schemas remain unchanged.
use crate::{
    exact_io::{load_checkpoint, load_selected_checkpoint, publish_new},
    scene::CliResult,
    takeoff_cli::{label, record},
};
use serde_json::{json, Value};
use std::path::Path;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    session_document::DocumentGeometryV2,
    workbench_quantities::{report, MeasureScope, MeasureTarget},
};

#[derive(Clone, Copy)]
struct Unit(&'static str, f64);
impl Unit {
    fn parse(s: &str) -> CliResult<Self> {
        match s {
            "mm" => Ok(Self("mm", 1000.)),
            "cm" => Ok(Self("cm", 100.)),
            "m" => Ok(Self("m", 1.)),
            "ft" => Ok(Self("ft", 1. / 0.3048)),
            "in" => Ok(Self("in", 1. / 0.0254)),
            _ => Err("Choose mm, cm, m, ft or in.".into()),
        }
    }
    fn name(self, power: i32) -> String {
        format!(
            "{}{}",
            self.0,
            match power {
                2 => "²",
                3 => "³",
                _ => "",
            }
        )
    }
}
const METRICS: [(&str, &str, &str, i32); 4] = [
    ("areaM2", "area", "Area", 2),
    ("volumeM3", "volume", "Volume", 3),
    ("lengthM", "length", "Length", 1),
    ("perimeterM", "perimeter", "Perimeter", 1),
];
fn convert_metrics(native: &Value, unit: Unit) -> Value {
    let mut result = serde_json::Map::new();
    for (source, key, _, power) in METRICS {
        let m = &native[source];
        let mut q = m.as_object().cloned().unwrap_or_default();
        q.insert(
            "value".into(),
            m["value"]
                .as_f64()
                .map_or(Value::Null, |v| json!(v * unit.1.powi(power))),
        );
        for bound in ["lower", "upper"] {
            if let Some(n) = m[bound].as_f64() {
                q.insert(bound.into(), json!(n * unit.1.powi(power)));
            }
        }
        result.insert(key.into(), q.into());
    }
    result.insert(
        "centroid".into(),
        native["centroidM"].as_array().map_or(Value::Null, |p| {
            json!(p
                .iter()
                .map(|v| v.as_f64().map(|n| n * unit.1))
                .collect::<Vec<_>>())
        }),
    );
    result.into()
}
fn display_report(mut r: Value, unit: Unit) -> Value {
    r["sourceSchema"] = r["schema"].clone();
    r["schema"] = json!("tomo.quantities.report/1");
    r["units"] = json!({"length":unit.0,"area":unit.name(2),"volume":unit.name(3)});
    for key in ["rows", "groups"] {
        if let Some(rows) = r[key].as_array_mut() {
            for row in rows {
                row["metrics"] = convert_metrics(&row["metrics"], unit);
            }
        }
    }
    if r.get("totals").is_some() {
        r["totals"] = convert_metrics(&r["totals"], unit);
    }
    r
}
fn text(v: &Value) -> String {
    label(v.as_str())
}
fn num(v: &Value) -> String {
    if let Some(n) = v.as_u64() {
        n.to_string()
    } else {
        v.as_f64().map_or_else(String::new, |n| n.to_string())
    }
}
fn csv(report: &Value, unit: Unit) -> String {
    let mut out = String::from("\u{feff}");
    let mut header = [
        "Record",
        "Document ID",
        "Revision",
        "ID",
        "Root ID",
        "Object ID",
        "Name",
        "Kind",
        "Instance path",
        "Layer ID",
        "Layer",
        "Layer path",
        "Material ID",
        "Material",
        "Material owner",
        "Material source",
        "Definition ID",
        "Definition",
        "Root count",
        "Leaf count",
        "Reason",
    ]
    .map(str::to_owned)
    .to_vec();
    for (_, _, name, power) in METRICS {
        header.extend([
            format!("{name} ({})", unit.name(power)),
            format!("{name} method"),
            format!("{name} lower ({})", unit.name(power)),
            format!("{name} upper ({})", unit.name(power)),
        ]);
    }
    for axis in ["X", "Y", "Z"] {
        header.push(format!("Centroid {axis} ({})", unit.0));
    }
    header.extend(
        [
            "Coverage",
            "Native Entity ID",
            "Part ID",
            "Root name",
            "Group memberships",
            "Locked",
            "Perimeter meaning",
        ]
        .map(str::to_owned),
    );
    record(&mut out, &header);
    let json_text = |v: &Value| {
        if v.is_null() {
            String::new()
        } else {
            v.to_string()
        }
    };
    let mut emit = |kind: &str, row: &Value, metrics: &Value| {
        let mut fields = vec![
            kind.into(),
            text(&report["documentId"]),
            num(&report["revision"]),
            text(&row["id"]),
            text(&row["rootId"]),
            text(&row["objectId"]),
            text(&row["name"]),
            text(&row["kind"]),
            json_text(&row["instancePath"]),
            text(&row["layer"]["id"]),
            text(&row["layer"]["name"]),
            json_text(&row["layer"]["path"]),
            text(&row["material"]["id"]),
            text(&row["material"]["name"]),
            text(&row["material"]["owner"]),
            text(&row["material"]["kind"]),
            text(&row["definition"]["id"]),
            text(&row["definition"]["name"]),
            num(&row["rootCount"]),
            num(&row["leafCount"]),
            text(&row["reason"]),
        ];
        for (_, key, _, _) in METRICS {
            let q = &metrics[key];
            fields.extend([
                num(&q["value"]),
                text(&q["method"]),
                num(&q["lower"]),
                num(&q["upper"]),
            ]);
        }
        for i in 0..3 {
            fields.push(num(&metrics["centroid"][i]));
        }
        fields.extend([
            json_text(&row["coverage"]),
            text(&row["entityId"]),
            text(&row["partId"]),
            text(&row["rootName"]),
            json_text(&row["groups"]),
            json_text(&row["locked"]),
            text(&report["perimeterMeaning"]),
        ]);
        record(&mut out, &fields);
    };
    for row in report["rows"].as_array().into_iter().flatten() {
        emit("object", row, &row["metrics"]);
    }
    for row in report["groups"].as_array().into_iter().flatten() {
        emit(
            row["kind"].as_str().unwrap_or("group"),
            row,
            &row["metrics"],
        );
    }
    if !report["totals"].is_null() {
        let row = json!({"name":"Grand Total","rootCount":report["rootCount"],"leafCount":report["leafCount"],"coverage":report["coverage"]});
        emit("total", &row, &report["totals"]);
    }
    for row in report["skipped"].as_array().into_iter().flatten() {
        emit("skipped", row, &Value::Null);
    }
    out
}
fn entity_kind(e: &KernelEntityV2) -> &'static str {
    match e {
        KernelEntityV2::Body { .. } => "body",
        KernelEntityV2::Curve { .. } => "curve",
        KernelEntityV2::Point { .. } => "point",
    }
}
fn target(session: &KernelSessionV2, id: String) -> MeasureTarget {
    let mut kind = session
        .entity(&EntityIdV2(id.clone()))
        .map(entity_kind)
        .unwrap_or("unknown");
    if let Some(graph) = session.document_graph() {
        if graph.instances.iter().any(|x| x.id.0 == id) {
            kind = "instance";
        } else if graph.groups.iter().any(|x| x.id.0 == id) {
            kind = "group";
        } else if let Some(o) = graph.objects.iter().find(|o| o.id.0 == id) {
            if let DocumentGeometryV2::SessionEntity { id } = &o.geometry {
                kind = session.entity(id).map(entity_kind).unwrap_or("unknown");
            }
        }
    }
    MeasureTarget {
        kind: kind.into(),
        id,
        body_id: None,
    }
}
const USAGE:&str="usage: tomo3d boq|takeoff|mass-props CHECKPOINT --workbench [--entity-id ID ...] [--unit mm|cm|m|ft|in] [--require-complete] [--format json|csv] [--out NEW.json|NEW.csv]";
pub(crate) fn run(args: &[String], command: &str) -> CliResult<Value> {
    let (file, flags) = args
        .split_first()
        .filter(|(p, _)| !p.is_empty() && !p.starts_with("--"))
        .ok_or(USAGE)?;
    let (mut output, mut format) = (None, None);
    let mut unit = Unit("m", 1.);
    let mut ids = Vec::new();
    let mut require_complete = false;
    let mut it = flags.iter().map(String::as_str);
    while let Some(k) = it.next() {
        match k {
            "--workbench" => continue,
            "--require-complete" => {
                require_complete = true;
                continue;
            }
            "--entity-id" | "--unit" | "--format" | "--out" => {}
            _ => return Err(format!("Unknown workbench quantity flag {k}; {USAGE}")),
        }
        let v = it
            .next()
            .filter(|v| !v.is_empty() && !v.starts_with("--"))
            .ok_or_else(|| format!("Missing value for {k}"))?;
        match k {
            "--entity-id" => ids.push(v.to_owned()),
            "--unit" => unit = Unit::parse(v)?,
            "--format" if matches!(v, "json" | "csv") => format = Some(v),
            "--format" => return Err("Choose json or csv.".into()),
            "--out" => output = Some(Path::new(v)),
            _ => unreachable!(),
        }
    }
    if let Some(p) = output {
        let suffix = match p
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("json") => "json",
            Some("csv") => "csv",
            _ => return Err("Choose a new .json or .csv output file.".into()),
        };
        if format.is_some_and(|f| f != suffix) {
            return Err("Format and output extension disagree.".into());
        }
        format = Some(suffix);
    }
    if format == Some("csv") && output.is_none() {
        return Err("CSV requires --out; stdout is JSON.".into());
    }
    let session = if ids.is_empty() {
        load_checkpoint(Path::new(file))?
    } else {
        load_selected_checkpoint(Path::new(file))?
    };
    let scope = (!ids.is_empty()).then(|| MeasureScope {
        targets: ids.into_iter().map(|id| target(&session, id)).collect(),
    });
    let mut raw = report(&session, scope.as_ref());
    raw["documentId"] = json!(session.session_id());
    let complete = !raw["coverage"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .any(|v| v["unavailable"].as_u64().unwrap_or(0) > 0);
    raw["complete"] = json!(complete);
    if require_complete && !complete {
        return Err("Some quantities could not be measured; check the report coverage.".into());
    }
    let result = display_report(raw, unit);
    if let Some(p) = output {
        let bytes = if format == Some("csv") {
            csv(&result, unit).into_bytes()
        } else {
            let mut b = serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?;
            b.push(b'\n');
            b
        };
        publish_new(p, &bytes)?;
        Ok(
            json!({"ok":true,"command":command,"complete":complete,"format":format,"output":p,"entities":result["leafCount"],"groups":result["groups"].as_array().map_or(0,Vec::len)}),
        )
    } else {
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_units_preserve_native_geometry_dimensions_and_distinguish_zero_from_unavailable() {
        let metric = |v| json!({"method":"analytic_numeric","value":v});
        let report = json!({"schema":"tomo.quantities/1","revision":7,"rows":[{"id":"wall","metrics":{
            "areaM2":metric(52.),"volumeM3":metric(24.),"lengthM":metric(0.),
            "perimeterM":{"method":"unavailable"},"centroidM":[1.,1.5,2.]
        }}],"groups":[],"skipped":[]});
        for unit in [
            Unit("mm", 1000.),
            Unit("cm", 100.),
            Unit("m", 1.),
            Unit("ft", 1. / 0.3048),
            Unit("in", 1. / 0.0254),
        ] {
            let out = display_report(report.clone(), unit);
            assert_eq!(out["schema"], "tomo.quantities.report/1");
            assert_eq!(out["units"]["length"], unit.0);
            let m = &out["rows"][0]["metrics"];
            assert_eq!(m["area"]["value"].as_f64(), Some(52. * unit.1.powi(2)));
            assert_eq!(m["volume"]["value"].as_f64(), Some(24. * unit.1.powi(3)));
            assert_eq!(m["length"]["value"].as_f64(), Some(0.));
            assert!(m["perimeter"]["value"].is_null());
            assert_eq!(m["centroid"][0].as_f64(), Some(unit.1));
        }
    }
    #[test]
    fn workbench_cli_cold_exact_box_and_spatial_curve_exports_real_si_results_and_bom() {
        use tomo_geom::{Plane, Vec3};
        use tomo_nurbs::brep::v2::{primitives::create_box, BodyId, Curve3D};
        let mut session = KernelSessionV2::new("quantity-cli").unwrap();
        session
            .import_entities_atomic_at(
                0,
                vec![
                    KernelEntityV2::Body {
                        body: create_box(
                            BodyId("wall".into()),
                            Plane::xy().try_into().unwrap(),
                            2.,
                            3.,
                            4.,
                        )
                        .unwrap(),
                    },
                    KernelEntityV2::Curve {
                        id: EntityIdV2("datum".into()),
                        curve: Curve3D::Line {
                            start: Vec3::zero(),
                            end: Vec3::new(0., 3., 4.),
                        },
                    },
                ],
            )
            .unwrap();
        let dir = std::env::temp_dir().join(format!("tomo-quantity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let input = dir.join("model.json");
        let json_file = dir.join("report.json");
        let csv_file = dir.join("report.csv");
        let saved = session.export_checkpoint_json().unwrap();
        std::fs::write(&input, &saved).unwrap();
        let argv = |out: &std::path::Path| {
            vec![
                input.to_string_lossy().into_owned(),
                "--workbench".into(),
                "--unit".into(),
                "mm".into(),
                "--entity-id".into(),
                "wall".into(),
                "--entity-id".into(),
                "datum".into(),
                "--out".into(),
                out.to_string_lossy().into_owned(),
            ]
        };
        assert_eq!(run(&argv(&json_file), "boq").unwrap()["ok"], true);
        assert_eq!(run(&argv(&csv_file), "boq").unwrap()["ok"], true);
        let r: Value = serde_json::from_slice(&std::fs::read(&json_file).unwrap()).unwrap();
        assert_eq!(r["leafCount"], 2);
        let totals = &r["totals"];
        assert!((totals["volume"]["value"].as_f64().unwrap() - 24e9).abs() < 1e-3);
        let area = &totals["area"];
        let expected = 52e6;
        assert!(
            area["value"]
                .as_f64()
                .is_some_and(|x| (x - expected).abs() < 1e-5)
                || area["lower"]
                    .as_f64()
                    .zip(area["upper"].as_f64())
                    .is_some_and(|(lo, hi)| lo <= expected && expected <= hi)
        );
        let datum = r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["entityId"] == "datum")
            .unwrap();
        assert_eq!(datum["metrics"]["length"]["value"].as_f64(), Some(5000.));
        let bytes = std::fs::read(&csv_file).unwrap();
        assert!(bytes.starts_with(&[0xef, 0xbb, 0xbf]));
        let csv = std::str::from_utf8(&bytes).unwrap();
        assert!(
            csv.contains("Volume (mm³)")
                && csv.contains("datum")
                && csv.contains("Native Entity ID")
        );
        assert_eq!(std::fs::read_to_string(&input).unwrap(), saved);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
