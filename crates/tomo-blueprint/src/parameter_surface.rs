//! Optional, versioned public authoring parameters for a Blueprint graph.
//!
//! This is deliberately separate from `BlueprintGraph` and its evaluator.
//! A valid legacy graph needs no public surface, and broken or future authoring
//! metadata does not prevent ordinary geometry evaluation. Only callers which
//! explicitly describe or override the public surface validate this metadata.
//! Literal rows use their actual backing node parameter/catalog default. Formula rows
//! are explicit opt-in and resolved into a temporary typed graph before evaluation.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::parameter_formulas::{self, FormulaRow, FormulaUnit};
use crate::{
    evaluator::shape_compat, node_catalog, BlueprintGraph, PinDirection, PinType, PinValue,
};

pub const PARAMETER_SURFACE_SCHEMA: &str = "tomo.blueprint.parameter-surface/1";
const MAX_SAFE_JS_INT: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParameterScope {
    Global,
    Cluster,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParameterControl {
    Slider,
    Number,
    Toggle,
    Text,
    Enum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParameterUnit {
    M,
    Mm,
    Deg,
    Rad,
    Ratio,
    Percent,
    Unitless,
}

impl ParameterUnit {
    fn formula_unit(self) -> FormulaUnit {
        // Reuse the authored storage unit, never the UI display unit.
        FormulaUnit::named(match self {
            Self::M => "m", Self::Mm => "mm", Self::Deg => "deg", Self::Rad => "rad",
            Self::Ratio => "ratio", Self::Percent => "percent", Self::Unitless => "unitless",
        }).expect("known public storage unit")
    }
    fn dimension(self) -> u8 {
        match self {
            Self::M | Self::Mm => 1,
            Self::Deg | Self::Rad => 2,
            Self::Ratio | Self::Percent => 3,
            Self::Unitless => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterTarget {
    pub node_id: String,
    pub param_key: String,
    pub pin_direction: PinDirection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterOption {
    pub label: String,
    pub value: PinValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicParameter {
    pub id: String,
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i64>,
    pub scope: ParameterScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cluster_id: Option<String>,
    pub target: ParameterTarget,
    pub pin_type: PinType,
    pub control: ParameterControl,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_unit: Option<ParameterUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_unit: Option<ParameterUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<PinValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<ParameterOption>>,
    /// Optional dependency expression; materialized into the same backing pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterSurface {
    pub schema: String,
    pub parameters: Vec<PublicParameter>,
}

/// The authoring surface plus the actual resolved catalog pin and its current
/// value. No duplicated persisted "current" field exists in PublicParameter.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterDescriptor {
    #[serde(flatten)]
    pub parameter: PublicParameter,
    pub node_kind: String,
    pub pin_name: String,
    pub current: PinValue,
    pub outside_recommended_range: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_in_options: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterSurfaceDescription {
    pub schema: &'static str,
    pub has_parameter_surface: bool,
    pub parameters: Vec<ParameterDescriptor>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParameterOverride {
    /// Stable public key or ID. Never a node label or unexposed internal key.
    pub parameter: String,
    /// Typed storage-unit value (not the display-unit value).
    pub value: PinValue,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedParameter {
    pub id: String,
    pub key: String,
    pub value: PinValue,
    pub outside_recommended_range: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppliedParameterOverrides {
    pub graph: BlueprintGraph,
    pub applied: Vec<AppliedParameter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code}: {message}")]
pub struct ParameterSurfaceError {
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    pub message: String,
}

fn error(
    code: &'static str,
    parameter: Option<&str>,
    message: impl Into<String>,
) -> ParameterSurfaceError {
    ParameterSurfaceError {
        code,
        parameter: parameter.map(str::to_owned),
        message: message.into(),
    }
}

fn invalid(p: &PublicParameter, message: impl Into<String>) -> ParameterSurfaceError {
    error("invalid_parameter", Some(&p.key), message)
}

fn safe_int(value: i64) -> bool {
    (-MAX_SAFE_JS_INT..=MAX_SAFE_JS_INT).contains(&value)
}

fn numeric(value: &PinValue) -> Option<f64> {
    match value {
        PinValue::Float(v) => Some(*v),
        PinValue::Int(v) => Some(*v as f64),
        _ => None,
    }
}

/// Public scalar values must be losslessly portable across Rust/JSON/JS.
/// This is a public control requirement, not a restriction on the graph engine.
fn valid_scalar(value: &PinValue, ty: PinType) -> bool {
    match (ty, value) {
        (PinType::Float, PinValue::Float(v)) => v.is_finite(),
        (PinType::Int, PinValue::Int(v)) => safe_int(*v),
        (PinType::Bool, PinValue::Bool(_)) | (PinType::String, PinValue::String(_)) => true,
        _ => false,
    }
}

fn in_options(p: &PublicParameter, value: &PinValue) -> Option<bool> {
    (p.control == ParameterControl::Enum).then(|| {
        p.options
            .as_ref()
            .is_some_and(|options| options.iter().any(|option| option.value == *value))
    })
}

fn outside_range(p: &PublicParameter, value: &PinValue) -> bool {
    numeric(value)
        .is_some_and(|v| p.min.is_some_and(|min| v < min) || p.max.is_some_and(|max| v > max))
}

fn check_metadata(p: &PublicParameter) -> Result<(), ParameterSurfaceError> {
    if p.id.trim().is_empty()
        || p.id.trim() != p.id
        || p.key.trim().is_empty()
        || p.key.trim() != p.key
        || p.label.trim().is_empty()
    {
        return Err(invalid(p, "public ID, key and label must be nonempty; IDs and keys may not have surrounding whitespace"));
    }
    if p.order.is_some_and(|order| !safe_int(order)) {
        return Err(invalid(p, "order must be a portable integer"));
    }
    let is_number = matches!(p.pin_type, PinType::Float | PinType::Int);
    let control_ok = match p.control {
        ParameterControl::Slider | ParameterControl::Number => is_number,
        ParameterControl::Toggle => p.pin_type == PinType::Bool,
        ParameterControl::Text => p.pin_type == PinType::String,
        ParameterControl::Enum => matches!(
            p.pin_type,
            PinType::Float | PinType::Int | PinType::Bool | PinType::String
        ),
    };
    if !control_ok {
        return Err(invalid(
            p,
            "control is incompatible with the pin's scalar type",
        ));
    }
    if let Some(formula) = &p.formula {
        if formula.trim().is_empty() || !is_number || !matches!(p.control, ParameterControl::Number | ParameterControl::Slider) {
            return Err(invalid(p, "a formula requires a nonempty numeric number/slider expression"));
        }
    }
    let storage = p.storage_unit.unwrap_or(ParameterUnit::Unitless);
    let display = p.display_unit.unwrap_or(storage);
    if storage.dimension() != display.dimension()
        || (!is_number && storage != ParameterUnit::Unitless)
    {
        return Err(invalid(
            p,
            "storage/display units must be compatible with the declared scalar type and dimension",
        ));
    }
    let bounds = [p.min, p.max, p.step];
    if (!is_number && bounds.iter().any(Option::is_some))
        || bounds.into_iter().flatten().any(|v| {
            !v.is_finite()
                || (p.pin_type == PinType::Int
                    && (v.fract() != 0.0 || v.abs() > MAX_SAFE_JS_INT as f64))
        })
        || matches!((p.min, p.max), (Some(min), Some(max)) if min > max)
        || p.step.is_some_and(|v| v <= 0.0)
    {
        return Err(invalid(p, "min/max/step must be finite, ordered numeric storage-unit recommendations; step must be positive"));
    }
    if let Some(default) = &p.default_value {
        if !valid_scalar(default, p.pin_type) {
            return Err(invalid(
                p,
                "defaultValue must match the declared portable scalar type",
            ));
        }
    }
    match (p.control, &p.options) {
        (ParameterControl::Enum, Some(options)) if !options.is_empty() => {
            for (i, option) in options.iter().enumerate() {
                if option.label.trim().is_empty()
                    || !valid_scalar(&option.value, p.pin_type)
                    || options[..i].iter().any(|prior| prior.value == option.value)
                {
                    return Err(invalid(
                        p,
                        "enum options require labels and unique values of the declared scalar type",
                    ));
                }
            }
            if p.default_value
                .as_ref()
                .is_some_and(|default| in_options(p, default) == Some(false))
            {
                return Err(invalid(
                    p,
                    "enum defaultValue must be one of the authored options",
                ));
            }
        }
        (ParameterControl::Enum, _) => {
            return Err(invalid(p, "enum control requires nonempty typed options"))
        }
        (_, Some(_)) => return Err(invalid(p, "options are only valid for an enum control")),
        _ => {}
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClusterMembership {
    id: String,
    node_ids: Vec<String>,
}

/// An explicit formula opts a graph into evaluation-time public metadata validation.
pub fn has_authored_parameter_formulas(authored:&Value)->bool {
    authored.get("parameterSurface").and_then(|surface|surface.get("parameters")).and_then(Value::as_array).is_some_and(|parameters| parameters.iter().any(|p| p.get("formula").is_some_and(|v|!v.is_null())))
}

/// Describe the optional public surface in the authored graph JSON. Pass the
/// same graph decoded as `BlueprintGraph`; all pins/values/wires are verified
/// against this typed graph and the real node catalog, never inferred by label.
/// A version/metadata error is confined to this public-surface operation.
/// This input snapshot validates targets and types but does not evaluate formulas;
/// the override parser can therefore inspect types before applying literal changes.
pub fn describe_parameter_inputs(
    graph: &BlueprintGraph,
    authored: &Value,
) -> Result<ParameterSurfaceDescription, ParameterSurfaceError> {
    let Some(raw) = authored.get("parameterSurface") else {
        return Ok(ParameterSurfaceDescription {
            schema: PARAMETER_SURFACE_SCHEMA,
            has_parameter_surface: false,
            parameters: vec![],
        });
    };
    let Some(schema) = raw.get("schema").and_then(Value::as_str) else {
        return Err(error(
            "invalid_surface",
            None,
            "parameterSurface requires a string schema",
        ));
    };
    if schema != PARAMETER_SURFACE_SCHEMA {
        return Err(error(
            "unsupported_surface_schema",
            None,
            format!("unsupported parameterSurface schema {schema}"),
        ));
    }
    let surface: ParameterSurface = serde_json::from_value(raw.clone()).map_err(|e| {
        error(
            "invalid_surface",
            None,
            format!("invalid parameterSurface: {e}"),
        )
    })?;

    let mut nodes = HashMap::with_capacity(graph.nodes.len());
    let mut ambiguous_nodes = HashSet::new();
    for node in &graph.nodes {
        if nodes.insert(node.id.as_str(), node).is_some() {
            ambiguous_nodes.insert(node.id.as_str());
        }
    }
    let catalog = node_catalog();
    let catalog: HashMap<_, _> = catalog
        .iter()
        .map(|spec| (spec.kind.as_str(), spec))
        .collect();
    let inbound: HashSet<_> = graph
        .wires
        .iter()
        .map(|wire| {
            let canonical = nodes
                .get(wire.to_node.as_str())
                .map_or(wire.to_pin.as_str(), |node| {
                    shape_compat::canonical_pin(
                        shape_compat::canonical_node_kind(&node.kind),
                        &wire.to_pin,
                    )
                });
            (wire.to_node.as_str(), canonical)
        })
        .collect();
    let old_center_nodes = shape_compat::old_center_wire_nodes(graph);
    // Normalize only actual exposed targets once; an authored graph can have
    // thousands of internal nodes and is not duplicated merely to describe it.
    let mut normalized = HashMap::new();
    let memberships: Vec<ClusterMembership> = if authored.get("clusters").is_some() || surface
        .parameters
        .iter()
        .any(|p| p.scope == ParameterScope::Cluster)
    {
        serde_json::from_value(
            authored
                .get("clusters")
                .cloned()
                .unwrap_or_else(|| Value::Array(vec![])),
        )
        .map_err(|e| {
            error(
                "invalid_clusters",
                None,
                format!("invalid cluster membership: {e}"),
            )
        })?
    } else {
        vec![]
    };
    let mut clusters = HashMap::new();
    let mut owners = HashSet::new();
    for cluster in &memberships {
        if cluster.id.trim().is_empty()
            || nodes.contains_key(cluster.id.as_str())
            || clusters.insert(cluster.id.as_str(), cluster).is_some()
            || cluster.node_ids.is_empty()
        {
            return Err(error(
                "invalid_clusters",
                None,
                format!("invalid or ambiguous cluster {}", cluster.id),
            ));
        }
        for member in &cluster.node_ids {
            if !nodes.contains_key(member.as_str())
                || ambiguous_nodes.contains(member.as_str())
                || !owners.insert(member.as_str())
            {
                return Err(error(
                    "invalid_clusters",
                    None,
                    format!(
                        "cluster {} has a missing or multiply owned member {member}",
                        cluster.id
                    ),
                ));
            }
        }
    }
    let mut aliases = HashMap::new();
    let mut targets = HashSet::new();
    let mut descriptors = Vec::with_capacity(surface.parameters.len());

    for (index, p) in surface.parameters.iter().enumerate() {
        check_metadata(p)?;
        for alias in [&p.id, &p.key] {
            if aliases
                .insert(alias.as_str(), index)
                .is_some_and(|prior| prior != index)
            {
                return Err(invalid(
                    p,
                    format!("duplicate or ambiguous public ID/key {alias}"),
                ));
            }
        }
        if !targets.insert((p.target.node_id.as_str(), p.target.param_key.as_str())) {
            return Err(invalid(
                p,
                "the same backing node parameter may only be exposed once",
            ));
        }
        let node_id = p.target.node_id.as_str();
        let param_key = p.target.param_key.as_str();
        let Some(node) = nodes
            .get(node_id)
            .copied()
            .filter(|_| !ambiguous_nodes.contains(node_id))
        else {
            return Err(invalid(
                p,
                format!("target node {node_id} is missing or ambiguous"),
            ));
        };
        let node = normalized.entry(node_id).or_insert_with(|| {
            shape_compat::normalized_node(node, old_center_nodes.contains(node_id))
        });
        let canonical_key = shape_compat::canonical_pin(&node.kind, param_key);
        if canonical_key != param_key {
            return Err(invalid(p,format!("use the canonical catalog pin {canonical_key} instead of legacy alias {param_key}")));
        }
        if p.scope == ParameterScope::Cluster {
            let owner = p
                .cluster_id
                .as_deref()
                .and_then(|id| clusters.get(id).copied());
            if !owner.is_some_and(|cluster| cluster.node_ids.iter().any(|id| id == node_id)) {
                return Err(invalid(
                    p,
                    "cluster-scoped target is not a member of the named cluster",
                ));
            }
        } else if p.cluster_id.is_some() {
            return Err(invalid(p, "a global parameter cannot have a clusterId"));
        }
        let Some(spec) = catalog.get(node.kind.as_str()) else {
            return Err(invalid(
                p,
                format!("unknown target node kind {}", node.kind),
            ));
        };
        let pin = match p.target.pin_direction {
            PinDirection::Input => spec.inputs.iter().find(|pin| pin.id == param_key),
            PinDirection::Output
                if param_key == "value"
                    && matches!(
                        node.kind.as_str(),
                        "input.float_slider"
                            | "input.int_slider"
                            | "input.float_literal"
                            | "input.int_literal"
                            | "input.bool_toggle"
                    ) =>
            {
                spec.outputs.iter().find(|pin| pin.id == param_key)
            }
            _ => {
                return Err(invalid(
                    p,
                    "only genuinely editable value-source outputs may be exposed",
                ))
            }
        };
        let Some(pin) = pin.filter(|pin| pin.pin_type == p.pin_type) else {
            return Err(invalid(
                p,
                "target pin does not exist or has a different catalog type",
            ));
        };
        if inbound.contains(&(node_id, param_key)) {
            return Err(invalid(
                p,
                "target parameter is wired; expose its upstream editable source instead",
            ));
        }
        let Some(current) = node
            .params
            .get(param_key)
            .or(pin.default_value.as_ref())
            .filter(|value| valid_scalar(value, p.pin_type))
            .cloned()
        else {
            return Err(invalid(
                p,
                "target has no portable scalar current value or catalog default",
            ));
        };
        descriptors.push(ParameterDescriptor {
            parameter: p.clone(),
            node_kind: node.kind.clone(),
            pin_name: pin.name.clone(),
            outside_recommended_range: outside_range(p, &current),
            current_in_options: in_options(p, &current),
            current,
        });
    }
    Ok(ParameterSurfaceDescription {
        schema: PARAMETER_SURFACE_SCHEMA,
        has_parameter_surface: true,
        parameters: descriptors,
    })
}

/// Evaluate the authored dependency formulas against the current scalar
/// snapshot. Existing literal controls keep their original representation;
/// only derived values are materialized. All formulas are validated before a
/// graph copy is changed, so one bad formula cannot leave partial edits.
fn resolve_formulas(description: &mut ParameterSurfaceDescription) -> Result<Vec<usize>, ParameterSurfaceError> {
    if !description.parameters.iter().any(|d| d.parameter.formula.is_some()) {
        return Ok(Vec::new());
    }
    let mut indexes = Vec::new();
    let mut rows = Vec::new();
    for (i, descriptor) in description.parameters.iter().enumerate() {
        let Some(value) = numeric(&descriptor.current) else { continue; };
        let p = &descriptor.parameter;
        indexes.push(i);
        rows.push(FormulaRow {
            id: &p.id, key: &p.key, unit: p.storage_unit.unwrap_or(ParameterUnit::Unitless).formula_unit(),
            value, formula: p.formula.as_deref(),
        });
    }
    let values = parameter_formulas::evaluate(&rows)
        .map_err(|e| error("invalid_formula", Some(&e.key), format!("{}: {}",e.key,e.message)))?;
    let mut derived = Vec::new();
    drop(rows);
    for (index, value) in indexes.into_iter().zip(values) {
        let d = &mut description.parameters[index];
        let p = &d.parameter;
        if p.formula.is_none() { continue; }
        let current = match p.pin_type {
            PinType::Float => PinValue::Float(value),
            PinType::Int => {
                let integer = value.round();
                let roundoff = (2.0 * f64::EPSILON * value.abs().max(1.0)).min(1e-9);
                if !integer.is_finite() || integer.abs() > MAX_SAFE_JS_INT as f64 || (value - integer).abs() > roundoff {
                    return Err(error("invalid_formula", Some(&p.key), "formula must produce a portable integral value"));
                }
                PinValue::Int(integer as i64)
            }
            _ => return Err(invalid(p, "formula target is not a number")),
        };
        if !valid_scalar(&current, p.pin_type) {
            return Err(error("invalid_formula", Some(&p.key), "formula result is not a portable scalar"));
        }
        d.outside_recommended_range = outside_range(p, &current);
        d.current_in_options = in_options(p, &current);
        d.current = current;
        derived.push(index);
    }
    Ok(derived)
}

/// The actual public view, including any authored derived formulas. Legacy
/// surfaces without formulas keep the original scalar-only behavior.
pub fn describe_parameter_surface(
    graph: &BlueprintGraph,
    authored: &Value,
) -> Result<ParameterSurfaceDescription, ParameterSurfaceError> {
    let mut description = describe_parameter_inputs(graph, authored)?;
    resolve_formulas(&mut description)?;
    Ok(description)
}
/// Atomic typed overrides of the exact exposed graph controls. All requests
/// are resolved and checked before creating the updated graph copy; no source
/// graph/metadata is rewritten. Bounds and steps are advisory editor domains,
/// never silently clamped or introduced as evaluator-wide geometry gates.
pub fn apply_parameter_overrides(
    graph: &BlueprintGraph,
    authored: &Value,
    overrides: &[ParameterOverride],
) -> Result<AppliedParameterOverrides, ParameterSurfaceError> {
    // Resolve literal overrides first; a valid override may fix an otherwise
    // undefined formula (e.g. a divisor currently zero).
    let mut description = describe_parameter_inputs(graph, authored)?;
    if !description.has_parameter_surface && !overrides.is_empty() {
        return Err(error(
            "missing_surface",
            None,
            "graph has no authored public parameterSurface",
        ));
    }
    let mut lookup = HashMap::new();
    for (i, descriptor) in description.parameters.iter().enumerate() {
        lookup.insert(descriptor.parameter.id.as_str(), i);
        lookup.insert(descriptor.parameter.key.as_str(), i);
    }
    let mut overridden = HashSet::new();
    let mut requests = Vec::with_capacity(overrides.len());
    for request in overrides {
        let Some(&i) = lookup.get(request.parameter.as_str()) else {
            return Err(error(
                "unknown_parameter",
                Some(&request.parameter),
                "no public parameter with that key or ID",
            ));
        };
        let p = &description.parameters[i].parameter;
        if !overridden.insert(i) {
            return Err(error(
                "duplicate_override",
                Some(&request.parameter),
                "parameter overridden more than once (including aliases)",
            ));
        }
        if p.formula.is_some() {
            return Err(error("derived_parameter", Some(&request.parameter), "change the dependency parameters, or edit/remove the formula instead of overriding its derived value"));
        }
        if !valid_scalar(&request.value, p.pin_type) || in_options(p, &request.value) == Some(false)
        {
            return Err(error(
                "invalid_override",
                Some(&request.parameter),
                "override must match the declared portable scalar type and authored enum choices",
            ));
        }
        requests.push((i, &request.value));
    }

    drop(lookup);
    let mut changed = Vec::with_capacity(overrides.len());
    for (i, value) in requests {
        description.parameters[i].current = value.clone();
        changed.push(i);
    }
    changed.extend(resolve_formulas(&mut description)?);
    let mut updated = graph.clone();
    let indexes: HashMap<_, _> = updated
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.clone(), i))
        .collect();
    let mut applied = Vec::with_capacity(changed.len());
    for i in changed {
        let descriptor = &description.parameters[i];
        let p = &descriptor.parameter;
        let value = &descriptor.current;
        let index = indexes[&p.target.node_id]; // already verified on this source graph
        updated.nodes[index]
            .params
            .insert(p.target.param_key.clone(), value.clone());
        applied.push(AppliedParameter {
            id: p.id.clone(),
            key: p.key.clone(),
            value: value.clone(),
            outside_recommended_range: outside_range(p, value),
        });
    }
    Ok(AppliedParameterOverrides {
        graph: updated,
        applied,
    })
}

/// Re-map only parsed references to controls copied together with the formula.
/// Return expressions keyed by the new stable parameter identity. External
/// controls remain referenced exactly as authored.
pub fn remap_parameter_formulas(graph:&BlueprintGraph,authored:&Value,copies:&HashMap<String,String>)->Result<HashMap<String,String>,ParameterSurfaceError>{
    let description=describe_parameter_surface(graph,authored)?;
    let mut aliases=HashMap::new();
    let mut ids=HashMap::new();
    for (i,d) in description.parameters.iter().enumerate(){
        aliases.insert(d.parameter.id.as_str(),i);
        aliases.insert(d.parameter.key.as_str(),i);
        ids.insert(d.parameter.id.as_str(),i);
    }
    let mut remap=HashMap::new();
    let mut destinations=HashSet::new();
    for (old,new) in copies {
        let index=ids.get(old.as_str()).copied().ok_or_else(||error("unknown_parameter",Some(old),"copy source is not an authored parameter ID"))?;
        if new.is_empty()||new.contains('}')||aliases.contains_key(new.as_str())||!destinations.insert(new.as_str()){
            return Err(error("invalid_copy",Some(old),"copied parameter identity must be new and unique"));
        }
        remap.insert(index,new.as_str());
    }
    let mut result=HashMap::new();
    for (&i,&new) in &remap {
        let parameter=&description.parameters[i].parameter;
        if let Some(formula)=&parameter.formula {
            let rewritten=parameter_formulas::rewrite_references(formula,&aliases,&remap)
                .map_err(|message|error("invalid_formula",Some(&parameter.key),message))?;
            result.insert(new.to_owned(),rewritten);
        }
    }
    Ok(result)
}
