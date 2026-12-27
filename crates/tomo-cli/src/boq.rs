//! Model-space bill of quantities. Geometry and durable layer IDs come from
//! the exact checkpoint; source units are already normalized by its importer.
#[path = "boq_geometry.rs"]
mod geometry;
use crate::{
    exact_io::{load_checkpoint, load_selected_checkpoint, publish_new},
    scene::CliResult,
    takeoff::{self, Quantity, TakeoffOptions},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentOwnerV2},
};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct BoqOptions {
    pub(crate) entity_ids: Vec<String>,
    pub(crate) require_complete: bool,
}
#[derive(Serialize, Debug)]
struct Issue {
    code: &'static str,
    message: String,
}
fn issue(code: &'static str, message: impl Into<String>) -> Issue {
    Issue {
        code,
        message: message.into(),
    }
}
fn empty(method: &'static str) -> Quantity {
    Quantity {
        method,
        value: None,
        lower: None,
        upper: None,
    }
}
fn numeric(v: f64) -> Quantity {
    Quantity {
        value: Some(v),
        ..empty("analytic_numeric")
    }
}
fn bounded(
    res: Result<[f64; 2], &'static str>,
    code: &'static str,
    issues: &mut Vec<Issue>,
) -> Quantity {
    match res {
        Ok([a, b]) => Quantity {
            lower: Some(a),
            upper: Some(b),
            ..empty("certified_interval")
        },
        Err(msg) => {
            issues.push(issue(code, msg));
            empty("unavailable")
        }
    }
}
#[derive(Serialize, Debug)]
struct Metrics<T> {
    bottom_area_m2: T,
    surface_area_m2: T,
    net_volume_m3: T,
    curve_length_m: T,
}
impl<T> Metrics<T> {
    fn items(&self) -> [(&'static str, &T); 4] {
        [
            ("bottom_area_m2", &self.bottom_area_m2),
            ("surface_area_m2", &self.surface_area_m2),
            ("net_volume_m3", &self.net_volume_m3),
            ("curve_length_m", &self.curve_length_m),
        ]
    }
}
#[derive(Serialize, Debug)]
struct Row {
    entity_id: String,
    kind: &'static str,
    layer_id: Option<String>,
    layer_name: Option<String>,
    #[serde(flatten)]
    metrics: Metrics<Quantity>,
    issues: Vec<Issue>,
}
#[derive(Default, Serialize, Debug)]
struct Subtotal {
    applicable_count: usize,
    missing_count: usize,
    analytic_subtotal: Option<f64>,
    interval_subtotal: Option<[f64; 2]>,
}
impl Subtotal {
    fn add(&mut self, q: &Quantity) -> CliResult<()> {
        if q.method == "not_applicable" {
            return Ok(());
        }
        self.applicable_count += 1;
        if let Some(n) = q.value {
            let s = self.analytic_subtotal.unwrap_or(0.) + n;
            if !s.is_finite() {
                return Err("BOQ layer subtotal overflow".into());
            }
            self.analytic_subtotal = Some(s);
        } else if let (Some(lo), Some(hi)) = (q.lower, q.upper) {
            let s = self.interval_subtotal.map_or([lo, hi], |[a, b]| {
                [(a + lo).next_down().max(0.), (b + hi).next_up()]
            });
            if !s[0].is_finite() || !s[1].is_finite() {
                return Err("BOQ layer interval overflow".into());
            }
            self.interval_subtotal = Some(s);
        } else {
            self.missing_count += 1;
        }
        Ok(())
    }
}
#[derive(Serialize, Debug)]
struct Layer {
    layer_id: Option<String>,
    layer_name: Option<String>,
    entity_count: usize,
    complete: bool,
    #[serde(flatten)]
    metrics: Metrics<Subtotal>,
}
#[derive(Serialize, Debug)]
pub(crate) struct BoqReport {
    schema: &'static str,
    pub(crate) complete: bool,
    units: [&'static str; 3],
    scope: &'static str,
    bottom_definition: &'static str,
    rows: Vec<Row>,
    layers: Vec<Layer>,
    notes: Vec<Issue>,
}
fn validated_ids(options: &BoqOptions) -> CliResult<BTreeSet<&str>> {
    const LIMIT: usize = 256;
    let ids: BTreeSet<_> = options.entity_ids.iter().map(String::as_str).collect();
    if ids.len() > LIMIT
        || ids.len() != options.entity_ids.len()
        || ids.iter().any(|s| s.trim().is_empty() || s.len() > 256)
    {
        return Err("BOQ requires at most 256 unique, nonempty IDs of 256 bytes or less".into());
    }
    Ok(ids)
}
pub(crate) fn boq_report(session: &KernelSessionV2, options: &BoqOptions) -> CliResult<BoqReport> {
    let ids = validated_ids(options)?;
    const LIMIT: usize = 256;
    let mut chosen = BTreeMap::new();
    let mut bodies = vec![];
    for (id, e) in session.entities() {
        if !ids.is_empty() && !ids.contains(id.0.as_str()) {
            continue;
        }
        if chosen.len() >= LIMIT {
            return Err("BOQ exceeds 256 model-space entities; filter with --entity-id".into());
        }
        if matches!(e, KernelEntityV2::Body { .. }) {
            bodies.push(id.0.clone());
        }
        chosen.insert(id.0.as_str(), e);
    }
    if let Some(id) = ids.iter().find(|id| !chosen.contains_key(**id)) {
        return Err(format!("unknown BOQ model-space entity {id:?}"));
    }
    let mut links = BTreeMap::new();
    let mut notes = vec![];
    if let Some(g) = session.document_graph() {
        if g.layers.len() + g.objects.len() + g.instances.len() + g.source_omissions.len() > 8192 {
            return Err("BOQ document table budget exceeded".into());
        }
        let layers: BTreeMap<_, _> = g.layers.iter().map(|l| (&l.id, l)).collect();
        for o in &g.objects {
            if let (DocumentOwnerV2::Model, DocumentGeometryV2::SessionEntity { id }) =
                (&o.owner, &o.geometry)
            {
                let layer = layers
                    .get(&o.layer)
                    .ok_or("BOQ model object has an unknown layer")?;
                if links
                    .insert(id.0.as_str(), (layer.id.0.as_str(), layer.name.as_str()))
                    .is_some()
                {
                    return Err("BOQ ambiguous model-space layer assignment".into());
                }
            }
        }
        if ids.is_empty() {
            let mut occurrences: Vec<_> = g
                .instances
                .iter()
                .filter(|i| i.owner == DocumentOwnerV2::Model)
                .collect();
            occurrences.sort_by_key(|i| &i.id);
            for i in occurrences {
                notes.push(issue(
                    "unresolved_block_instance",
                    format!(
                        "Instance {} was not expanded; template {} was not counted.",
                        i.id.0, i.definition.0
                    ),
                ));
            }
            if !g.source_omissions.is_empty() {
                notes.push(issue(
                    "upstream_source_omissions",
                    format!(
                        "{} source entries omitted before BOQ",
                        g.source_omissions.len()
                    ),
                ));
            }
        }
    }
    let mut mass = if bodies.is_empty() {
        BTreeMap::new()
    } else {
        takeoff::takeoff_report(
            session,
            &TakeoffOptions {
                entity_ids: bodies,
                ..Default::default()
            },
        )?
        .rows
        .into_iter()
        .map(|r| (r.entity_id.clone(), r))
        .collect()
    };
    let mut rows = vec![];
    let mut groups = BTreeMap::new();
    let mut complete = notes.is_empty();
    for (id, e) in chosen {
        let mut issues = vec![];
        let na = || empty("not_applicable");
        let (kind, metrics) = match e {
            KernelEntityV2::Point { .. } => (
                "point",
                Metrics {
                    bottom_area_m2: na(),
                    surface_area_m2: na(),
                    net_volume_m3: na(),
                    curve_length_m: na(),
                },
            ),
            KernelEntityV2::Curve { curve, .. } => (
                "curve",
                Metrics {
                    bottom_area_m2: na(),
                    surface_area_m2: na(),
                    net_volume_m3: na(),
                    curve_length_m: bounded(
                        geometry::length(curve),
                        "curve_length_unavailable",
                        &mut issues,
                    ),
                },
            ),
            KernelEntityV2::Body { body } => {
                let b = mass
                    .remove(id)
                    .ok_or("BOQ kernel measurement missing entity")?;
                for i in b.issues.into_iter().filter(|i| {
                    matches!(
                        i.code,
                        "surface_area_unavailable" | "solid_moments_unavailable"
                    )
                }) {
                    issues.push(issue(i.code, i.message));
                }
                let bottom = if !b.is_solid {
                    na()
                } else if b.volume_m3.is_none() {
                    bounded(
                        Err("solid proof unavailable"),
                        "bottom_area_unavailable",
                        &mut issues,
                    )
                } else {
                    bounded(
                        geometry::bottom(body),
                        "bottom_area_unavailable",
                        &mut issues,
                    )
                };
                (
                    if b.is_solid { "solid" } else { "sheet" },
                    Metrics {
                        bottom_area_m2: bottom,
                        surface_area_m2: b.surface_area_m2,
                        net_volume_m3: if b.is_solid {
                            b.volume_m3
                                .map(numeric)
                                .unwrap_or_else(|| empty("unavailable"))
                        } else {
                            na()
                        },
                        curve_length_m: na(),
                    },
                )
            }
        };
        let layer = links.get(id).copied();
        let (layer_id, layer_name) = (
            layer.map(|l| l.0.to_string()),
            layer.map(|l| l.1.to_string()),
        );
        let g = groups.entry(layer_id.clone()).or_insert_with(|| Layer {
            layer_id: layer_id.clone(),
            layer_name: layer_name.clone(),
            entity_count: 0,
            complete: notes.is_empty(),
            metrics: Metrics {
                bottom_area_m2: Subtotal::default(),
                surface_area_m2: Subtotal::default(),
                net_volume_m3: Subtotal::default(),
                curve_length_m: Subtotal::default(),
            },
        });
        g.metrics.bottom_area_m2.add(&metrics.bottom_area_m2)?;
        g.metrics.surface_area_m2.add(&metrics.surface_area_m2)?;
        g.metrics.net_volume_m3.add(&metrics.net_volume_m3)?;
        g.metrics.curve_length_m.add(&metrics.curve_length_m)?;
        g.entity_count += 1;
        g.complete &= issues.is_empty();
        complete &= issues.is_empty();
        rows.push(Row {
            entity_id: id.into(),
            layer_id,
            layer_name,
            kind,
            metrics,
            issues,
        });
    }
    if options.require_complete && !complete {
        let i = notes
            .first()
            .or_else(|| rows.iter().flat_map(|r| &r.issues).next());
        return Err(format!(
            "BOQ incomplete: {}",
            i.map_or("unmeasured quantity", |i| i.message.as_str())
        ));
    }
    Ok(BoqReport{schema:"tomo.boq/1",complete,units:["m","m2","m3"],scope:if ids.is_empty(){"document_model_space"}else{"selected_model_entities"},bottom_definition:"Net trimmed horizontal material contact faces at minimum world Z; not a projected silhouette.",rows,layers:groups.into_values().collect(),notes})
}

fn report_csv(r: &BoqReport) -> CliResult<String> {
    use crate::takeoff_cli::{label, record};
    let mut s="record_kind,entity_id,layer_id,layer_name,metric,method,value,lower,upper,missing_count,complete,details_json\r\n".to_owned();
    let ser = |v: Value| serde_json::to_string(&v).map_err(|e| e.to_string());
    let num = |n: Option<f64>| n.map_or_else(String::new, |v| v.to_string());
    let mut line = |kind: &str,
                    id: Option<&str>,
                    lid: Option<&str>,
                    name: Option<&str>,
                    metric: &str,
                    method: &str,
                    value: Option<f64>,
                    lo: Option<f64>,
                    hi: Option<f64>,
                    missing: usize,
                    complete: bool,
                    details: &str| {
        record(
            &mut s,
            &[
                kind.into(),
                label(id),
                label(lid),
                label(name),
                metric.into(),
                method.into(),
                num(value),
                num(lo),
                num(hi),
                missing.to_string(),
                complete.to_string(),
                details.into(),
            ],
        );
    };
    line(
        "report",
        None,
        None,
        None,
        "",
        "",
        None,
        None,
        None,
        0,
        r.complete,
        &ser(
            json!({"schema":r.schema,"scope":r.scope,"units":r.units,"bottom_definition":r.bottom_definition,"notes":r.notes}),
        )?,
    );
    for row in &r.rows {
        let details = ser(
            json!({"entity_id":row.entity_id,"layer_id":row.layer_id,"layer_name":row.layer_name,"kind":row.kind,"issues":row.issues}),
        )?;
        for (key, q) in row.metrics.items() {
            line(
                "entity",
                Some(&row.entity_id),
                row.layer_id.as_deref(),
                row.layer_name.as_deref(),
                key,
                q.method,
                q.value,
                q.lower,
                q.upper,
                usize::from(q.method == "unavailable"),
                row.issues.is_empty(),
                &details,
            );
        }
    }
    for g in &r.layers {
        for (key, q) in g.metrics.items() {
            let details = ser(
                json!({"layer_id":g.layer_id,"layer_name":g.layer_name,"entity_count":g.entity_count,"applicable_count":q.applicable_count}),
            )?;
            let mut emit = |method: &str, v: Option<f64>, ab: Option<[f64; 2]>| {
                line(
                    "layer",
                    None,
                    g.layer_id.as_deref(),
                    g.layer_name.as_deref(),
                    key,
                    method,
                    v,
                    ab.map(|b| b[0]),
                    ab.map(|b| b[1]),
                    q.missing_count,
                    g.complete,
                    &details,
                )
            };
            if q.analytic_subtotal.is_some() {
                emit("analytic_numeric", q.analytic_subtotal, None);
            }
            if q.interval_subtotal.is_some() {
                emit("certified_interval", None, q.interval_subtotal);
            }
            if q.interval_subtotal.is_none() && q.analytic_subtotal.is_none() {
                emit(
                    if q.applicable_count == 0 {
                        "not_applicable"
                    } else {
                        "unavailable"
                    },
                    None,
                    None,
                );
            }
        }
    }
    Ok(s)
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    if args.iter().any(|arg|arg=="--workbench") {return crate::workbench_quantity_cli::run(args,"boq");}
    let usage="usage: tomo3d boq CHECKPOINT [--entity-id ID ...] [--require-complete] [--format json|csv] [--out NEW.json|NEW.csv]";
    let (file, flags) = args
        .split_first()
        .filter(|(p, _)| !p.is_empty() && !p.starts_with("--"))
        .ok_or(usage)?;
    let mut opt = BoqOptions::default();
    let (mut format, mut output) = (None, None);
    let mut seen = BTreeSet::new();
    let mut it = flags.iter().map(String::as_str);
    while let Some(k) = it.next() {
        if k != "--entity-id" && !seen.insert(k) {
            return Err(format!("duplicate BOQ flag {k}"));
        }
        if k == "--require-complete" {
            opt.require_complete = true;
            continue;
        }
        if !matches!(k, "--format" | "--out" | "--entity-id") {
            return Err(format!("unknown BOQ flag {k}; {usage}"));
        }
        let v = it
            .next()
            .filter(|v| !v.is_empty() && !v.starts_with("--"))
            .ok_or_else(|| format!("missing value for {k}"))?;
        match k {
            "--entity-id" => opt.entity_ids.push(v.into()),
            "--out" => output = Some(Path::new(v)),
            _ if matches!(v, "json" | "csv") => format = Some(v),
            _ => return Err("--format must be json or csv".into()),
        }
    }
    if let Some(p) = output {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let f = match ext.as_deref() {
            Some("csv") => "csv",
            Some("json") => "json",
            _ => return Err("BOQ --out extension must be .csv or .json".into()),
        };
        if format.is_some_and(|v| v != f) {
            return Err("BOQ --format conflicts with --out".into());
        }
        format = Some(f);
    }
    if format == Some("csv") && output.is_none() {
        return Err("--format csv requires --out; stdout is always JSON".into());
    }
    // Larger history carrier alone is not an increased measurement budget.
    // Explicit limited ID selection is required for the larger native checkpoint read path.
    let ids = validated_ids(&opt)?;
    let session = if ids.is_empty() {
        load_checkpoint(Path::new(file))?
    } else {
        load_selected_checkpoint(Path::new(file))?
    };
    let report = boq_report(&session, &opt)?;
    if let Some(p) = output {
        let bytes = if format == Some("csv") {
            report_csv(&report)?.into_bytes()
        } else {
            let mut b = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
            b.push(b'\n');
            b
        };
        publish_new(p, &bytes)?;
        Ok(
            json!({"ok":true,"command":"boq","complete":report.complete,"format":format,"output":p,"entities":report.rows.len(),"layers":report.layers.len()}),
        )
    } else {
        serde_json::to_value(report).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
#[path = "boq_tests.rs"]
mod tests;
