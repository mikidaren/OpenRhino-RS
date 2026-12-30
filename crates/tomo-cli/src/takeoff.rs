//! Read-only, model-space quantities from the authoritative B-Rep, never its
//! display mesh. A numeric analytic result and a certified interval are
//! different output methods, including when grouping measurements.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    measure::{self, AreaBounds, ExtremumBounds},
    session::KernelSessionV2,
    session_document::{
        DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentMaterialSourceV2,
        DocumentOwnerV2,
    },
    BrepBodyV2, Curve3D, ShellKind, Surface3D,
};

const TOLERANCE: f64 = 1e-9;
// Native documents can carry many small independent analytic members.
// Keep the expensive interval path separately bounded, and cap actual
// aggregate topology rather than treating an industrial body count as work.
pub(crate) const MAX_QUANTITY_ENTITIES: usize = 65_536;
const MAX_INTERVAL_BODIES: usize = 16;

pub(crate) fn check_quantity_metadata(graph: &DocumentGraphV2) -> Result<(), String> {
    let records = [
        graph.objects.len(),
        graph.layers.len(),
        graph.materials.len(),
        graph.instances.len(),
        graph.source_omissions.len(),
    ]
    .into_iter()
    .fold(0usize, usize::saturating_add);
    if records > MAX_QUANTITY_ENTITIES {
        return Err(format!(
            "quantity reports support at most {MAX_QUANTITY_ENTITIES} document metadata records"
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct TakeoffOptions {
    pub(crate) entity_ids: Vec<String>,
    pub(crate) curtain_entity_ids: Vec<String>,
    pub(crate) area_error_m2: f64,
    pub(crate) bounds_error_m: f64,
    pub(crate) require_complete: bool,
}

impl Default for TakeoffOptions {
    fn default() -> Self {
        Self {
            entity_ids: vec![],
            curtain_entity_ids: vec![],
            area_error_m2: 0.01,
            bounds_error_m: 0.001,
            require_complete: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Quantity {
    pub(crate) method: &'static str,
    pub(crate) value: Option<f64>,
    pub(crate) lower: Option<f64>,
    pub(crate) upper: Option<f64>,
}

impl Quantity {
    fn empty(method: &'static str) -> Self {
        Self {
            method,
            value: None,
            lower: None,
            upper: None,
        }
    }
    fn analytic(value: f64) -> Option<Self> {
        (value.is_finite() && value >= 0.).then(|| Self {
            value: Some(value),
            ..Self::empty("analytic_numeric")
        })
    }
    fn bounded(bounds: AreaBounds) -> Option<Self> {
        (bounds.lower.is_finite()
            && bounds.upper.is_finite()
            && bounds.lower >= 0.
            && bounds.lower <= bounds.upper)
            .then(|| Self {
                lower: Some(bounds.lower),
                upper: Some(bounds.upper),
                ..Self::empty("certified_interval")
            })
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TakeoffBounds {
    pub(crate) method: &'static str,
    pub(crate) min_lo: [f64; 3],
    pub(crate) min_hi: [f64; 3],
    pub(crate) max_lo: [f64; 3],
    pub(crate) max_hi: [f64; 3],
}

impl TakeoffBounds {
    fn bounded(b: ExtremumBounds) -> Option<Self> {
        let r = Self {
            method: "certified_interval",
            min_lo: b.min_lo,
            min_hi: b.min_hi,
            max_lo: b.max_lo,
            max_hi: b.max_hi,
        };
        (0..3)
            .all(|i| {
                [r.min_lo[i], r.min_hi[i], r.max_lo[i], r.max_hi[i]]
                    .into_iter()
                    .all(f64::is_finite)
                    && r.min_lo[i] <= r.min_hi[i]
                    && r.max_lo[i] <= r.max_hi[i]
                    && r.min_lo[i] <= r.max_lo[i]
                    && r.min_hi[i] <= r.max_hi[i]
            })
            .then_some(r)
    }

    fn analytic(min: Vec3, max: Vec3) -> Option<Self> {
        let min = xyz(min);
        let max = xyz(max);
        let mut b = Self::bounded(ExtremumBounds {
            min_lo: min,
            min_hi: min,
            max_lo: max,
            max_hi: max,
        })?;
        b.method = "analytic_numeric";
        Some(b)
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct TakeoffIssue {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

fn issue(code: &'static str, message: impl Into<String>) -> TakeoffIssue {
    TakeoffIssue {
        code,
        message: message.into(),
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct TakeoffRow {
    pub(crate) entity_id: String,
    pub(crate) layer_id: Option<String>,
    pub(crate) layer_name: Option<String>,
    pub(crate) material_id: Option<String>,
    pub(crate) material_name: Option<String>,
    pub(crate) is_solid: bool,
    pub(crate) volume_m3: Option<f64>,
    pub(crate) centroid_m: Option<[f64; 3]>,
    pub(crate) surface_area_m2: Quantity,
    pub(crate) curtain_area_m2: Quantity,
    pub(crate) bounds_m: Option<TakeoffBounds>,
    pub(crate) issues: Vec<TakeoffIssue>,
}

#[derive(Debug, Serialize)]
pub(crate) struct TakeoffGroup {
    pub(crate) layer_id: Option<String>,
    pub(crate) layer_name: Option<String>,
    pub(crate) material_id: Option<String>,
    pub(crate) material_name: Option<String>,
    pub(crate) body_count: usize,
    pub(crate) solid_count: usize,
    pub(crate) measured_solid_count: usize,
    /// Known subtotal; compare solid_count and measured_solid_count before use.
    pub(crate) volume_m3: Option<f64>,
    pub(crate) surface_area_analytic_m2: Option<f64>,
    pub(crate) surface_area_bounded_m2: Quantity,
    pub(crate) curtain_area_analytic_m2: Option<f64>,
    pub(crate) curtain_area_bounded_m2: Quantity,
    pub(crate) complete: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct TakeoffReport {
    pub(crate) schema: &'static str,
    pub(crate) complete: bool,
    pub(crate) rows: Vec<TakeoffRow>,
    pub(crate) groups: Vec<TakeoffGroup>,
    pub(crate) notes: Vec<TakeoffIssue>,
}

fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn spline_geometry(body: &BrepBodyV2) -> bool {
    body.faces.iter().any(|f| {
        matches!(
            &f.surface,
            Surface3D::NurbsSurface { .. }
                | Surface3D::RevolvedSurface { .. }
                | Surface3D::ExtrudedSurface {
                    profile: Curve3D::NurbsCurve { .. },
                    ..
                }
        )
    }) || body
        .edges
        .iter()
        .any(|e| matches!(&e.curve, Curve3D::NurbsCurve { .. }))
}

#[derive(Default)]
struct Grouping<'a> {
    layer: Option<(&'a DocumentIdV2, &'a str)>,
    material: Option<(&'a DocumentIdV2, &'a str)>,
    unresolved: bool,
}

type DocumentAssignments<'a> = BTreeMap<&'a str, Grouping<'a>>;

fn assignments(graph: &DocumentGraphV2) -> DocumentAssignments<'_> {
    let layers: BTreeMap<_, _> = graph.layers.iter().map(|item| (&item.id, item)).collect();
    let materials: BTreeMap<_, _> = graph
        .materials
        .iter()
        .map(|item| (&item.id, item))
        .collect();
    graph
        .objects
        .iter()
        .filter_map(|obj| {
            let (DocumentOwnerV2::Model, DocumentGeometryV2::SessionEntity { id }) =
                (&obj.owner, &obj.geometry)
            else {
                return None;
            };
            let layer = layers.get(&obj.layer).copied();
            let material_id = match obj.material_source {
                DocumentMaterialSourceV2::Object => obj.material.as_ref(),
                DocumentMaterialSourceV2::Layer => layer.and_then(|l| l.material.as_ref()),
                // A model-space object has no proved occurrence parent.
                DocumentMaterialSourceV2::Parent => None,
            };
            let material = material_id.and_then(|id| materials.get(id)).copied();
            let unresolved = layer.is_none()
                || matches!(obj.material_source, DocumentMaterialSourceV2::Parent)
                || (material_id.is_some() && material.is_none());
            Some((
                id.0.as_str(),
                Grouping {
                    layer: layer.map(|l| (&l.id, l.name.as_str())),
                    material: material.map(|m| (&m.id, m.name.as_str())),
                    unresolved,
                },
            ))
        })
        .collect()
}

fn area_result(
    r: Result<AreaBounds, tomo_nurbs::brep::v2::BrepV2Error>,
    issues: &mut Vec<TakeoffIssue>,
    code: &'static str,
) -> Quantity {
    match r {
        Ok(b) => Quantity::bounded(b).unwrap_or_else(|| {
            issues.push(issue(
                code,
                "The certified area interval is not finite and ordered.",
            ));
            Quantity::empty("unavailable")
        }),
        Err(e) => {
            issues.push(issue(code, e.to_string()));
            Quantity::empty("unavailable")
        }
    }
}

fn body_row(
    id: &str,
    body: &BrepBodyV2,
    group: &Grouping<'_>,
    curtain: bool,
    options: &TakeoffOptions,
) -> TakeoffRow {
    let mut issues = Vec::new();
    if group.unresolved {
        issues.push(issue(
            "unresolved_group_assignment",
            "Layer or material assignment is not proved by the model-space object record.",
        ));
    }
    let solid = body.shells.iter().any(|s| s.kind == ShellKind::Outer)
        && !body.shells.iter().any(|s| s.kind == ShellKind::Open);
    let spline = spline_geometry(body);
    // Curved NURBS area is never taken from a scalar measure call. That path
    // may not carry a certified area interval even for an admitted volume.
    let analytic = if solid && !spline {
        Some(measure::measure_with_tolerance(body, TOLERANCE))
    } else {
        None
    };
    let (volume_m3, centroid_m) = if !solid {
        // An open sheet has area but no solid volume or volume centroid.
        (None, None)
    } else {
        let moment = match analytic.as_ref() {
            Some(m) => m
                .as_ref()
                .map(|m| (m.volume, m.centroid))
                .map_err(ToString::to_string),
            None => measure::volume_centroid(body, TOLERANCE)
                .map(|m| (m.volume, m.centroid))
                .map_err(|e| e.to_string()),
        };
        match moment {
            Ok((v, c)) if v.is_finite() && v > 0. && xyz(c).into_iter().all(f64::is_finite) => {
                (Some(v), Some(xyz(c)))
            }
            Ok(_) => {
                issues.push(issue(
                    "solid_moments_unavailable",
                    "Non-finite or non-positive certified solid moments.",
                ));
                (None, None)
            }
            Err(e) => {
                issues.push(issue("solid_moments_unavailable", e));
                (None, None)
            }
        }
    };
    let surface_area_m2 = match analytic.as_ref() {
        Some(Ok(m)) => Quantity::analytic(m.area).unwrap_or_else(|| {
            issues.push(issue(
                "surface_area_unavailable",
                "Non-finite analytic surface area.",
            ));
            Quantity::empty("unavailable")
        }),
        // An analytic scalar failure does not foreclose a certified interval
        // for a plane-only or other explicitly supported subdivision.
        _ => area_result(
            measure::spline_area_bounds(body, TOLERANCE, options.area_error_m2),
            &mut issues,
            "surface_area_unavailable",
        ),
    };
    let bounds_m = match analytic.as_ref() {
        Some(Ok(m)) => TakeoffBounds::analytic(m.bounds.min, m.bounds.max).or_else(|| {
            issues.push(issue(
                "bounds_unavailable",
                "Non-finite or unordered analytic bounds.",
            ));
            None
        }),
        _ => match measure::spline_bounds(body, TOLERANCE, options.bounds_error_m) {
            Ok(b) => TakeoffBounds::bounded(b).or_else(|| {
                issues.push(issue(
                    "bounds_unavailable",
                    "Non-finite or unordered extremum intervals.",
                ));
                None
            }),
            Err(e) => {
                issues.push(issue("bounds_unavailable", e.to_string()));
                None
            }
        },
    };
    let curtain_area_m2 = if !curtain {
        Quantity::empty("not_requested")
    } else if solid {
        issues.push(issue(
            "curtain_area_unavailable",
            "Select an open curtain sheet, not a closed solid.",
        ));
        Quantity::empty("unavailable")
    } else if let ([shell], [face]) = (body.shells.as_slice(), body.faces.as_slice()) {
        if shell.kind != ShellKind::Open {
            issues.push(issue(
                "curtain_area_unavailable",
                "The selected sheet is not a certified open curtain shell.",
            ));
            Quantity::empty("unavailable")
        } else if matches!(&face.surface, Surface3D::Plane { .. }) {
            if surface_area_m2.method == "unavailable" {
                issues.push(issue(
                    "curtain_area_unavailable",
                    "The planar curtain sheet's net area was not certified.",
                ));
            }
            surface_area_m2.clone()
        } else {
            // This kernel entry proves an exactly affine flat support and
            // integrates the actual trimmed area, including any cut-outs.
            area_result(
                measure::affine_sheet_bounds(
                    body,
                    TOLERANCE,
                    options.area_error_m2,
                    options.bounds_error_m,
                )
                .map(|m| m.area),
                &mut issues,
                "curtain_area_unavailable",
            )
        }
    } else {
        issues.push(issue(
            "curtain_area_unavailable",
            "No certified development for this multi-face or nondevelopable curtain object.",
        ));
        Quantity::empty("unavailable")
    };

    TakeoffRow {
        entity_id: id.into(),
        layer_id: group.layer.map(|(id, _)| id.0.clone()),
        layer_name: group.layer.map(|(_, n)| n.into()),
        material_id: group.material.map(|(id, _)| id.0.clone()),
        material_name: group.material.map(|(_, n)| n.into()),
        is_solid: solid,
        volume_m3,
        centroid_m,
        surface_area_m2,
        curtain_area_m2,
        bounds_m,
        issues,
    }
}

fn sum_numeric(total: &mut Option<f64>, contribution: Option<f64>) -> Result<(), String> {
    if let Some(x) = contribution {
        let n = total.unwrap_or(0.) + x;
        if !n.is_finite() {
            return Err("takeoff group numeric subtotal exceeds finite binary64 range".into());
        }
        *total = Some(n);
    }
    Ok(())
}

fn sum_bounded(total: &mut Quantity, source: &Quantity) -> Result<(), String> {
    if let (Some(lower), Some(upper)) = (source.lower, source.upper) {
        let bounds = match (total.lower, total.upper) {
            (Some(a), Some(b)) => AreaBounds {
                lower: (a + lower).next_down().max(0.),
                upper: (b + upper).next_up(),
            },
            _ => AreaBounds { lower, upper },
        };
        *total = Quantity::bounded(bounds)
            .ok_or("takeoff group bounded subtotal exceeds finite binary64 range")?;
    }
    Ok(())
}

fn groups(rows: &[TakeoffRow]) -> Result<Vec<TakeoffGroup>, String> {
    let mut groups = BTreeMap::new();
    for row in rows {
        let g = groups
            .entry((row.layer_id.clone(), row.material_id.clone()))
            .or_insert_with(|| TakeoffGroup {
                layer_id: row.layer_id.clone(),
                layer_name: row.layer_name.clone(),
                material_id: row.material_id.clone(),
                material_name: row.material_name.clone(),
                body_count: 0,
                solid_count: 0,
                measured_solid_count: 0,
                volume_m3: None,
                surface_area_analytic_m2: None,
                surface_area_bounded_m2: Quantity::empty("no_certified_subtotal"),
                curtain_area_analytic_m2: None,
                curtain_area_bounded_m2: Quantity::empty("no_certified_subtotal"),
                complete: true,
            });
        g.body_count += 1;
        g.solid_count += usize::from(row.is_solid);
        g.measured_solid_count += usize::from(row.volume_m3.is_some());
        g.complete &= row.issues.is_empty();
        sum_numeric(&mut g.volume_m3, row.volume_m3)?;
        sum_numeric(&mut g.surface_area_analytic_m2, row.surface_area_m2.value)?;
        sum_bounded(&mut g.surface_area_bounded_m2, &row.surface_area_m2)?;
        sum_numeric(&mut g.curtain_area_analytic_m2, row.curtain_area_m2.value)?;
        sum_bounded(&mut g.curtain_area_bounded_m2, &row.curtain_area_m2)?;
    }
    Ok(groups.into_values().collect())
}

fn identifiers(ids: &[String]) -> Result<BTreeSet<&str>, String> {
    if ids.len() > MAX_QUANTITY_ENTITIES {
        return Err(format!(
            "takeoff supports at most {MAX_QUANTITY_ENTITIES} selected bodies"
        ));
    }
    let mut out = BTreeSet::new();
    for id in ids {
        if id.is_empty() || id.len() > 256 || !out.insert(id.as_str()) {
            return Err("takeoff IDs must be unique, nonempty and at most 256 bytes".into());
        }
    }
    Ok(out)
}

pub(crate) fn takeoff_report(
    session: &KernelSessionV2,
    options: &TakeoffOptions,
) -> Result<TakeoffReport, String> {
    for (key, value) in [
        ("area_error_m2", options.area_error_m2),
        ("bounds_error_m", options.bounds_error_m),
    ] {
        if !value.is_finite() || value <= 0. {
            return Err(format!("takeoff {key} must be positive and finite"));
        }
    }
    let requested = identifiers(&options.entity_ids)?;
    let curtain = identifiers(&options.curtain_entity_ids)?;
    if !requested.is_empty() && !curtain.is_subset(&requested) {
        return Err("curtain selection must be contained in the requested entity IDs".into());
    }
    let graph = session.document_graph();
    if let Some(graph) = graph {
        check_quantity_metadata(graph)?;
    }
    let mut notes = vec![];
    let mut omitted = false;
    if let Some(g) = graph {
        if requested.is_empty() {
            for inst in g
                .instances
                .iter()
                .filter(|i| i.owner == DocumentOwnerV2::Model)
            {
                omitted = true;
                notes.push(issue("unresolved_block_instance", format!(
                    "Instance {} references definition {}; this occurrence transform was not evaluated or counted.",
                    inst.id.0, inst.definition.0
                )));
            }
            if !g.source_omissions.is_empty() {
                omitted = true;
                notes.push(issue("upstream_source_omissions", format!(
                    "{} native document table entries were previously omitted; totals are not whole-source-file quantities.",
                    g.source_omissions.len()
                )));
            }
        }
        if !g.definitions.is_empty() {
            notes.push(issue("definition_templates_not_counted", "Definition records are templates, not model-space quantities; their geometry is never counted directly."));
        }
    }
    let metadata = graph.map(assignments).unwrap_or_default();
    let unassigned = Grouping::default();
    let mut chosen = BTreeMap::new();
    let (mut curves, mut points) = (0, 0);
    for (id, entity) in session.entities() {
        if !requested.is_empty() && !requested.contains(id.0.as_str()) {
            continue;
        }
        match entity {
            KernelEntityV2::Body { body } => {
                if chosen.len() == MAX_QUANTITY_ENTITIES {
                    return Err(format!("takeoff supports at most {MAX_QUANTITY_ENTITIES} model-space bodies; filter the selection"));
                }
                chosen.insert(id.0.as_str(), body);
            }
            KernelEntityV2::Point { .. } if requested.is_empty() => points += 1,
            KernelEntityV2::Point { .. } => return Err(format!("takeoff entity {} is a point, not a B-Rep body", id.0)),
            KernelEntityV2::Curve { .. } if requested.is_empty() => curves += 1,
            KernelEntityV2::Curve { .. } => {
                return Err(format!(
                    "takeoff entity {} is a curve, not a B-Rep body",
                    id.0
                ))
            }
        }
    }
    if points != 0 {
        notes.push(issue("points_not_measured", format!("{points} model-space points have no solid or sheet quantities.")));
    }
    if curves != 0 {
        notes.push(issue(
            "curves_not_measured",
            format!("{curves} standalone model-space curves have no solid or sheet quantities."),
        ));
    }
    if let Some(id) = requested
        .iter()
        .chain(&curtain)
        .find(|id| !chosen.contains_key(**id))
    {
        return Err(format!("takeoff model-space body {id} does not exist"));
    }
    if !crate::lint_v2::within_report_topology_budget(chosen.values().copied()) {
        return Err("takeoff exceeds the combined topology or spline sample budget; filter the selection".into());
    }
    if chosen
        .values()
        .filter(|b| spline_geometry(b) || b.shells.iter().any(|s| s.kind == ShellKind::Open))
        .count()
        > MAX_INTERVAL_BODIES
    {
        return Err(format!("takeoff interval work is limited to {MAX_INTERVAL_BODIES} spline or open bodies per report; filter the selection"));
    }
    let rows: Vec<_> = chosen
        .into_iter()
        .map(|(id, body)| {
            body_row(
                id,
                body,
                metadata.get(id).unwrap_or(&unassigned),
                curtain.contains(id),
                options,
            )
        })
        .collect();
    // A report with no bodies is useful as an explicit empty/omission report.
    let complete = !omitted && rows.iter().all(|row| row.issues.is_empty());
    if options.require_complete && !complete {
        let sample = rows
            .iter()
            .find_map(|r| {
                r.issues
                    .first()
                    .map(|i| format!("{}: {}", r.entity_id, i.message))
            })
            .or_else(|| {
                notes
                    .iter()
                    .find(|i| {
                        matches!(
                            i.code,
                            "unresolved_block_instance" | "upstream_source_omissions"
                        )
                    })
                    .map(|i| i.message.clone())
            })
            .unwrap_or_else(|| "See diagnostic takeoff report.".into());
        return Err(format!("takeoff is incomplete: {sample}"));
    }
    let mut groups = groups(&rows)?;
    // Unmeasured model occurrences may contribute to any group after
    // inheritance and nesting; do not mark their known subtotals complete.
    if omitted {
        for group in &mut groups {
            group.complete = false;
        }
    }
    Ok(TakeoffReport {
        schema: "tomo.takeoff/1",
        complete,
        groups,
        rows,
        notes,
    })
}

#[cfg(test)]
#[path = "takeoff_tests.rs"]
mod tests;
