//! Machine-readable authoring parameter inspection and exact Bake overrides.
//! All validation/graph changes belong to the shared tomo-blueprint surface.
use serde_json::{json, Value};
use std::{collections::HashMap, fs::File, io};
use tomo_blueprint::{
    apply_parameter_overrides, describe_parameter_surface, AppliedParameterOverrides,
    BlueprintGraph, ParameterOverride, PinType, PinValue,
};

use crate::scene::CliResult;

const USAGE: &str = "usage: tomo3d blueprint describe <graph.json> [--json] | tomo3d blueprint validate-parameters <graph.json> [--json]";

pub(crate) fn load_authored_graph(input: &str) -> CliResult<(Value, BlueprintGraph)> {
    let raw: Value = serde_json::from_reader(io::BufReader::new(
        File::open(input).map_err(|e| e.to_string())?,
    ))
    .map_err(|e| format!("invalid Blueprint graph: {e}"))?;
    let graph =
        serde_json::from_value(raw.clone()).map_err(|e| format!("invalid Blueprint graph: {e}"))?;
    Ok((raw, graph))
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let [operation, path, trailing @ ..] = args else {
        return Err(USAGE.into());
    };
    if !matches!(operation.as_str(), "describe" | "validate-parameters")
        || path.starts_with("--")
        || (!trailing.is_empty() && trailing != ["--json"])
    {
        return Err(USAGE.into());
    }
    let (raw, graph) = load_authored_graph(path)?;
    let description = describe_parameter_surface(&graph, &raw).map_err(|e| e.to_string())?;
    let mut result = serde_json::to_value(&description).map_err(|e| e.to_string())?;
    result["ok"] = json!(true);
    result["command"] = json!(format!("blueprint {operation}"));
    result["source_graph"] = json!(path);
    result["parameter_count"] = json!(description.parameters.len());
    if operation == "validate-parameters" {
        result["valid"] = json!(true);
    }
    Ok(result)
}

/// Parse explicit JSON scalars according to the authored pin, not a guessed
/// value/name. The engine then atomically validates and applies every request.
pub(crate) fn apply_public_assignments(
    graph: &BlueprintGraph,
    raw: &Value,
    assignments: &[String],
) -> CliResult<AppliedParameterOverrides> {
    let description = describe_parameter_surface(graph, raw).map_err(|e| e.to_string())?;
    if !description.has_parameter_surface {
        return Err("missing_surface: graph has no authored public parameterSurface".into());
    }
    let mut pins = HashMap::new();
    for descriptor in &description.parameters {
        let p = &descriptor.parameter;
        pins.insert(p.id.as_str(), p.pin_type);
        pins.insert(p.key.as_str(), p.pin_type);
    }
    let mut overrides = Vec::with_capacity(assignments.len());
    for assignment in assignments {
        let Some((key, source)) = assignment
            .split_once('=')
            .filter(|(key, _)| !key.is_empty())
        else {
            return Err(
                "invalid_override: --set expects public-key-or-ID=<JSON scalar in storage units>"
                    .into(),
            );
        };
        let Some(ty) = pins.get(key).copied() else {
            return Err(format!(
                "unknown_parameter: {key} is not an authored public parameter"
            ));
        };
        let value: Value = serde_json::from_str(source).map_err(|e| {
            format!("invalid_override: {key} requires a JSON scalar in storage units: {e}")
        })?;
        let value = match ty {
            PinType::Float => value
                .as_f64()
                .filter(|v| v.is_finite())
                .map(PinValue::Float),
            PinType::Int => value.as_i64().map(PinValue::Int),
            PinType::Bool => value.as_bool().map(PinValue::Bool),
            PinType::String => value.as_str().map(|v| PinValue::String(v.to_owned())),
            _ => None,
        }
        .ok_or_else(|| format!("invalid_override: {key} requires a JSON scalar matching {ty:?}"))?;
        overrides.push(ParameterOverride {
            parameter: key.to_owned(),
            value,
        });
    }
    apply_parameter_overrides(graph, raw, &overrides).map_err(|e| e.to_string())
}
