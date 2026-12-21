//! Explicit mapping wrapper for the native IFC4 writer. A typed product
//! role is caller-authored metadata, never guessed from the geometry.
//! This route is read-only on the source checkpoint and mapping.
use super::ToolArgs;
use crate::{
    exact_io::{load_checkpoint, publish_new, read_limited_utf8},
    named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use tomo_nurbs::brep::v2::{command::EntityIdV2, session::KernelSessionV2};

const MAX_MAPPING_BYTES: usize = 64 * 1024;
const MAX_BODY_ID_BYTES: usize = 255;
const MAX_IFC_BYTES: usize = 16 * 1024 * 1024;
const MAPPING_SCHEMA: &str = "tomo.ifc-exact-mapping/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    expected_revision: u64,
    body_id: String,
    mapping: Value,
}
struct Request {
    session: KernelSessionV2,
    body_id: EntityIdV2,
    mapping: Value,
    output: PathBuf,
    cardinal_facets: bool,
    advanced_brep: bool,
}
fn named_tree(value: &Value) -> bool {
    match value {
        Value::Array(_) => false,
        Value::Object(fields) => fields.values().all(named_tree),
        _ => true,
    }
}
fn named_rows(value: &Value, maximum: usize) -> bool {
    value.as_array().is_some_and(|rows| {
        rows.len() <= maximum && rows.iter().all(|row| row.is_object() && named_tree(row))
    })
}
fn exact_number(value: &Value) -> bool {
    let Some(f) = value.as_f64() else {
        return false;
    };
    // Raw large integer JSON coordinates must not silently round when
    // converted to binary64. Floats already carry their parsed f64 value.
    f.is_finite()
        && f.abs() <= 9_007_199_254_740_991.
        && if let Some(n) = value.as_i64() {
            f as i128 == i128::from(n)
        } else if let Some(n) = value.as_u64() {
            f as u128 == u128::from(n)
        } else {
            true
        }
}
fn named_model(value: &Value) -> bool {
    let Some(fields) = value.as_object() else {
        return false;
    };
    if fields.keys().any(|k| {
        !matches!(
            k.as_str(),
            "project" | "spatial" | "materials" | "occurrences"
        )
    }) || !value["project"].is_object()
        || !named_tree(&value["project"])
        || !named_rows(&value["spatial"], 16)
        || !named_rows(&value["materials"], 8)
        || !named_rows(&value["occurrences"], 1)
    {
        return false;
    }
    let occurrences = value["occurrences"].as_array().expect("checked named rows");
    if occurrences.len() != 1 {
        return false;
    }
    if !value["spatial"]
        .as_array()
        .expect("checked rows")
        .iter()
        .all(|r| {
            let frame = &r["world_frame"];
            frame.as_object().is_some_and(|fields| fields.len() == 4)
                && ["origin", "x_axis", "y_axis", "normal"].iter().all(|k| {
                    frame[*k].as_object().is_some_and(|v| {
                        v.len() == 3
                            && ["x", "y", "z"]
                                .iter()
                                .all(|c| v.get(*c).is_some_and(exact_number))
                    })
                })
        })
    {
        return false;
    }
    // Explicit nullable options must not silently disappear in a derived
    // Option field. No positional alternate record encoding is admitted.
    ["material", "quantity"].iter().all(|k| {
        occurrences[0]
            .get(*k)
            .is_some_and(|v| v.is_null() || v.is_object())
    }) && occurrences[0]
        .get("layer")
        .is_none_or(|v| v.is_null() || v.is_object())
}
fn parse_manifest(path: &Path, id: &str) -> CliResult<Manifest> {
    let text = read_limited_utf8(path, MAX_MAPPING_BYTES)?;
    let Unique(value) =
        serde_json::from_str(&text).map_err(|e| format!("invalid IFC mapping: {e}"))?;
    if !value.is_object() || !named_model(&value["mapping"]) {
        return Err("IFC mapping needs bounded named project/spatial/material records and exactly one explicit occurrence".into());
    }
    let manifest: Manifest =
        serde_json::from_value(value).map_err(|e| format!("invalid IFC mapping: {e}"))?;
    if manifest.schema != MAPPING_SCHEMA {
        return Err("unsupported IFC mapping schema".into());
    }
    if manifest.body_id != id || manifest.mapping["occurrences"][0]["body_id"].as_str() != Some(id)
    {
        return Err("IFC mapping body_id differs from the selected live BodyID".into());
    }
    Ok(manifest)
}
fn prepare(args: &[String]) -> CliResult<Request> {
    let options = ToolArgs::new(
        args,
        &["--body-id", "--mapping", "--out"],
        &["--cardinal-facets","--advanced-brep"],
        "kernel ifc-export <checkpoint> --body-id ID --mapping META.json --out NEW.ifc [--cardinal-facets|--advanced-brep]",
    )?;
    if options.flag("--cardinal-facets") && options.flag("--advanced-brep") {
        return Err("IFC geometry profiles are mutually exclusive".into());
    }
    let id = options.required("--body-id")?;
    if id.trim().is_empty()
        || id.trim() != id
        || id.len() > MAX_BODY_ID_BYTES
        || id.chars().any(char::is_control)
    {
        return Err("IFC export requires one explicit bounded BodyID".into());
    }
    let output = PathBuf::from(options.required("--out")?);
    if crate::scene::extension(&output) != "ifc" {
        return Err("native IFC output requires an .ifc path".into());
    }
    match fs::symlink_metadata(&output) {
        Ok(_) => return Err("exact output already exists; refusing to overwrite".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(format!("cannot inspect IFC output path: {e}")),
    }
    let manifest = parse_manifest(Path::new(options.required("--mapping")?), id)?;
    let session = load_checkpoint(options.path)?;
    if manifest.expected_revision != session.revision() {
        return Err("IFC mapping checkpoint revision mismatch".into());
    }
    if session.document_graph().is_some_and(|g| {
        !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
    }) {
        return Err("unsupported IFC source: definitions, instances or source omissions outside flat single-body export".into());
    }
    let body_id = EntityIdV2(id.into());
    session.body(&body_id).map_err(|e| e.to_string())?;
    Ok(Request {
        session,
        body_id,
        mapping: manifest.mapping,
        output,
        cardinal_facets: options.flag("--cardinal-facets"),
        advanced_brep: options.flag("--advanced-brep"),
    })
}

/// Publish one genuine native IFC4 file only after the entire explicit
/// source/semantic and writer receipt have passed. No legacy route is used.
pub(super) fn run(args: &[String]) -> CliResult<Value> {
    use tomo_cad::ifc4::{
        ifc_guid, write_ifc4, write_ifc4_with_advanced, write_ifc4_with_cardinal_facets, Ifc4Model,
    };
    let request = prepare(args)?;
    let model: Ifc4Model = serde_json::from_value(request.mapping)
        .map_err(|e| format!("invalid IFC semantic mapping: {e}"))?;
    let [selected] = model.occurrences.as_slice() else {
        return Err("IFC export requires exactly one explicit product".into());
    };
    if selected.body_id.0 != request.body_id.0 {
        return Err("IFC occurrence does not match selected BodyID".into());
    }
    let body = request
        .session
        .body(&request.body_id)
        .map_err(|e| e.to_string())?;
    let native = if request.advanced_brep {
        write_ifc4_with_advanced(&model, &[body])
    } else if request.cardinal_facets {
        write_ifc4_with_cardinal_facets(&model, &[body])
    } else {
        write_ifc4(&model, &[body])
    }
    .map_err(|e| e.to_string())?;
    let [receipt] = native.occurrences.as_slice() else {
        return Err("IFC writer did not return exactly one occurrence receipt".into());
    };
    let expected_guid = ifc_guid(&selected.uuid).map_err(|e| e.to_string())?;
    if receipt.source_body_id != body.id
        || receipt.global_id != expected_guid
        || receipt.product_row == 0
        || receipt.representation_row == 0
        || receipt.class != selected.class
        || receipt.storey_id != selected.storey_id
        || receipt.material_id.as_deref()
            != selected.material.as_ref().map(|m| m.material_id.as_str())
        || receipt.world_frame != body.placement.frame()
        || receipt.shape_representation_row == 0
        || receipt.layer_id.as_deref() != selected.layer.as_ref().map(|l| l.id.as_str())
        || receipt.layer_name.as_deref() != selected.layer.as_ref().map(|l| l.name.as_str())
        || receipt.layer_identifier.as_deref()
            != selected
                .layer
                .as_ref()
                .and_then(|l| l.identifier.as_deref())
    {
        return Err("IFC writer returned inconsistent source identity".into());
    }
    let wants_volume = selected.quantity.as_ref().is_some_and(|q| q.volume);
    let wants_area = selected.quantity.as_ref().is_some_and(|q| q.surface_area);
    if receipt.volume_m3.is_some() != wants_volume
        || receipt.surface_area_m2.is_some() != wants_area
        || receipt.quantity_method.is_some() != (wants_volume || wants_area)
    {
        return Err("IFC writer quantity receipt does not match explicit request".into());
    }
    if native.text.is_empty() || native.text.len() > MAX_IFC_BYTES {
        return Err("native IFC output exceeds the CLI byte budget or is empty".into());
    }
    publish_new(&request.output, native.text.as_bytes())?;
    Ok(
        json!({"schema":"tomo.ifc-exact-export/1","command":"kernel ifc-export","ok":true,
        "ifc_schema":"IFC4","scope":"single_selected_exact_body","complete_scene_export":false,
        "geometry_profile":if request.advanced_brep{"advanced_brep"}else if request.cardinal_facets{"cardinal_facets"}else{"strict_default"},
        "source_body_id":receipt.source_body_id,"source_revision":request.session.revision(),
        "metadata_source":"caller_authored","ifc_class":receipt.class,"storey_id":receipt.storey_id,
        "material_id":receipt.material_id,"units":"metre",
        "layer_id":receipt.layer_id,"layer_name":receipt.layer_name,"layer_identifier":receipt.layer_identifier,
        "shape_representation_row":receipt.shape_representation_row,
        "global_id":receipt.global_id,"geometry_kind":receipt.geometry_kind,"native_occurrence":receipt,
        "product_row":receipt.product_row,"representation_row":receipt.representation_row,
        "volume_m3":receipt.volume_m3,"surface_area_m2":receipt.surface_area_m2,
        "bytes":native.text.len(),"out":request.output}),
    )
}
