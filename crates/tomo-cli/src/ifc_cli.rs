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
const MAX_MODEL_MAPPING_BYTES: usize = 64 * 1024 * 1024;
const MAX_MODEL_OCCURRENCES: usize = tomo_cad::ifc4::MAX_IFC4_PRODUCTS;
// Use the native batched query capacity, not its small interactive single-root
// budget. One indexed traversal covers the model's ordered root instances.
const MAX_ROOT_LEAVES: usize = 32_768;
const MAX_BODY_ID_BYTES: usize = 255;
const MAX_IFC_BYTES: usize = tomo_cad::ifc4::MAX_IFC4_SPF_BYTES;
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
    named_model_n(value, 1, 1)
}
fn named_model_n(value: &Value, min: usize, max: usize) -> bool {
    let Some(fields) = value.as_object() else {
        return false;
    };
    if fields.keys().any(|k| {
        !matches!(
            k.as_str(),
            "project" | "spatial" | "materials" | "occurrences" | "assemblies"
        )
    }) || !value["project"].is_object()
        || !named_tree(&value["project"])
        || !named_rows(&value["spatial"], if max == 1 { 16 } else { 512 })
        || !named_rows(&value["materials"], if max == 1 { 8 } else { 512 })
        || !named_rows(&value["occurrences"], max)
    {
        return false;
    }
    let occurrences = value["occurrences"].as_array().expect("checked named rows");
    if !(min..=max).contains(&occurrences.len()) {
        return false;
    }
    let valid_frame = |frame: &Value| {
        frame.as_object().is_some_and(|fields| fields.len() == 4)
            && ["origin", "x_axis", "y_axis", "normal"].iter().all(|k| {
                frame[*k].as_object().is_some_and(|v| {
                    v.len() == 3
                        && ["x", "y", "z"]
                            .iter()
                            .all(|c| v.get(*c).is_some_and(exact_number))
                })
            })
    };
    if !value["spatial"]
        .as_array()
        .expect("checked rows")
        .iter()
        .all(|r| valid_frame(&r["world_frame"]))
    {
        return false;
    }
    if let Some(assemblies) = value.get("assemblies") {
        let Some(rows) = assemblies.as_array() else {
            return false;
        };
        if rows.len() > max || !rows.iter().all(|row| {
            row.as_object().is_some_and(|fields| {
                fields.iter().all(|(key, value)| {
                    if key == "member_uuids" {
                        value.as_array().is_some_and(|members| {
                            members.len() <= max && !members.is_empty() && members.iter().all(Value::is_string)
                        })
                    } else {
                        named_tree(value)
                    }
                }) && valid_frame(&row["world_frame"])
            })
        }) {
            return false;
        }
    }
    // Explicit nullable options must not silently disappear in a derived
    // Option field. No positional alternate record encoding is admitted.
    occurrences.iter().all(|o| {
        ["material", "quantity"]
            .iter()
            .all(|k| o.get(*k).is_some_and(|v| v.is_null() || v.is_object()))
            && o.get("layer").is_none_or(|v| v.is_null() || v.is_object())
    })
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelOpening {
    host_body_id: String,
    opening_body_id: String,
    uuid: String,
    name: String,
    relation_uuid: String,
    predefined_type: tomo_cad::ifc4::Ifc4OpeningType,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelManifest {
    schema: String,
    expected_revision: u64,
    mapping: tomo_cad::ifc4::Ifc4Model,
    profiles: Vec<tomo_cad::ifc4::Ifc4ProfileBinding>,
    openings: Vec<ModelOpening>,
    #[serde(default)]
    fills: Vec<tomo_cad::ifc4::Ifc4Filling>,
    #[serde(default)]
    source_occurrences: Vec<BlockOccurrenceBinding>,
    #[serde(default)]
    logical_products: Vec<tomo_cad::ifc4::Ifc4LogicalProduct>,
    #[serde(default)]
    logical_openings: Vec<tomo_cad::ifc4::Ifc4LogicalOpening>,
}

/// Stable exchange-body id plus the actual immutable native occurrence path.
/// Its world placement is always read from the kernel, never accepted from metadata.
#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct BlockOccurrenceBinding {
    body_id: String,
    source_body_id: String,
    object_id: String,
    instance_path: Vec<String>,
}

fn resolve_block_exchange(
    session: &KernelSessionV2,
    bindings: &[BlockOccurrenceBinding],
) -> CliResult<Vec<tomo_nurbs::brep::v2::BrepBodyV2>> {
    use std::collections::{BTreeMap, BTreeSet};
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        session_document::{DocumentGeometryV2, DocumentOwnerV2},
        BodyId, RigidPlacement,
    };
    if bindings.is_empty() {
        return Ok(vec![]);
    }
    let graph = session
        .document_graph()
        .ok_or("block IFC requires native document graph")?;
    let objects = graph
        .objects
        .iter()
        .map(|o| (o.id.0.as_str(), o))
        .collect::<BTreeMap<_, _>>();
    let roots = graph
        .instances
        .iter()
        .filter(|i| matches!(i.owner, DocumentOwnerV2::Model))
        .map(|i| i.id.clone())
        .collect::<Vec<_>>();
    let leaves = session
        .resolve_document_occurrence_leaves_batch(&roots, MAX_ROOT_LEAVES)
        .map_err(|e| format!("IFC exact occurrence placement: {e}"))?;
    let mut actual = BTreeMap::new();
    for leaf in leaves {
        let object = objects
            .get(leaf.object_id.0.as_str())
            .ok_or("native occurrence object missing")?;
        if !matches!(&object.geometry, DocumentGeometryV2::DefinitionEntity { entity } if entity.body().is_some()) {
            return Err("IFC occurrence is not a native B-Rep body".into());
        }
        let key = (
            leaf.instance_path
                .iter()
                .map(|p| p.0.clone())
                .collect::<Vec<_>>(),
            leaf.object_id.0.clone(),
        );
        if actual.insert(key, leaf).is_some() || actual.len() > MAX_MODEL_OCCURRENCES {
            return Err("duplicate or over-budget native IFC occurrence".into());
        }
    }
    let mut used = BTreeSet::new();
    let mut result = Vec::new();
    for binding in bindings {
        let key = (binding.instance_path.clone(), binding.object_id.clone());
        let leaf = actual
            .remove(&key)
            .ok_or("unknown or duplicated IFC occurrence path")?;
        if leaf.entity_id.0 != binding.source_body_id || !used.insert(binding.body_id.clone()) {
            return Err("IFC occurrence identity differs from native source".into());
        }
        let obj = objects[leaf.object_id.0.as_str()];
        let DocumentGeometryV2::DefinitionEntity { entity } = &obj.geometry else {
            return Err("native block body missing".into());
        };
        let body = entity.body().ok_or("native block body missing")?;
        let m = leaf.geometry_to_world;
        let col = |i: usize| Vec3::new(m[0][i], m[1][i], m[2][i]);
        let placement = RigidPlacement::try_from(Plane {
            origin: col(3),
            x_axis: col(0),
            y_axis: col(1),
            normal: col(2),
        })
        .map_err(|_| {
            "IFC block occurrence must have representable orientation preserving rigid placement"
        })?;
        if leaf.orientation_reversed {
            return Err("IFC block occurrence reflection unsupported by rigid exchange".into());
        }
        let mut body = body.clone();
        body.id = BodyId(binding.body_id.clone());
        body.placement = placement;
        result.push(body);
    }
    if !actual.is_empty() {
        return Err("IFC semantic mapping omitted actual block occurrences".into());
    }
    Ok(result)
}

fn resolve_factorized_exchange(
    session: &KernelSessionV2,
    m: &ModelManifest,
) -> CliResult<(
    Vec<tomo_nurbs::brep::v2::BrepBodyV2>,
    tomo_cad::ifc4::Ifc4FactorManifest,
)> {
    use std::collections::{BTreeMap, BTreeSet};
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        session_document::{DocumentGeometryV2, DocumentOwnerV2},
        BodyId, RigidPlacement,
    };
    let graph = session
        .document_graph()
        .ok_or("logical IFC requires actual native block graph")?;
    let objects = graph
        .objects
        .iter()
        .map(|o| (o.id.0.as_str(), o))
        .collect::<BTreeMap<_, _>>();
    let roots = graph
        .instances
        .iter()
        .filter(|i| matches!(i.owner, DocumentOwnerV2::Model))
        .map(|i| i.id.clone())
        .collect::<Vec<_>>();
    let leaves = session
        .resolve_document_occurrence_factors_batch(&roots, MAX_ROOT_LEAVES)
        .map_err(|e| e.to_string())?;
    let mut actual = BTreeMap::new();
    for leaf in leaves {
        let key = (
            leaf.instance_path
                .iter()
                .map(|p| p.0.clone())
                .collect::<Vec<_>>(),
            leaf.object_id.0.clone(),
        );
        if actual.insert(key, leaf).is_some() || actual.len() > MAX_MODEL_OCCURRENCES {
            return Err("duplicate or over-budget logical native IFC occurrence".into());
        }
    }
    let products = m.mapping.occurrences.iter()
        .map(|p| (p.body_id.0.as_str(), p)).collect::<BTreeMap<_, _>>();
    let storeys = m.mapping.spatial.iter()
        .map(|s| (s.id.as_str(), s)).collect::<BTreeMap<_, _>>();
    let mut result = Vec::with_capacity(m.source_occurrences.len() + m.logical_openings.len());
    let mut factors = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let frame = |matrix: [[f64; 4]; 4]| -> CliResult<Plane> {
        let col = |i: usize| Vec3::new(matrix[0][i], matrix[1][i], matrix[2][i]);
        let frame = Plane {
            origin: col(3),
            x_axis: col(0),
            y_axis: col(1),
            normal: col(2),
        };
        if matrix[3] != [0., 0., 0., 1.] || RigidPlacement::try_from(frame).is_err() {
            return Err("factorized IFC requires rigid native charts".into());
        }
        Ok(frame)
    };
    for binding in &m.source_occurrences {
        let leaf = actual
            .remove(&(binding.instance_path.clone(), binding.object_id.clone()))
            .ok_or("unknown logical IFC occurrence path")?;
        if leaf.entity_id.0 != binding.source_body_id
            || !ids.insert(&binding.body_id)
            || leaf.orientation_reversed
        {
            return Err("logical IFC actual source differs or reflected".into());
        }
        let obj = objects
            .get(leaf.object_id.0.as_str())
            .ok_or("native object missing")?;
        let DocumentGeometryV2::DefinitionEntity { entity } = &obj.geometry else {
            return Err("logical native body missing".into());
        };
        let body = entity.body().ok_or("logical native body missing")?;
        let product = products.get(binding.body_id.as_str())
            .ok_or("logical IFC body not mapped")?;
        let storey = storeys.get(product.storey_id.as_str())
            .ok_or("logical IFC storey not mapped")?;
        let mut chain = leaf
            .instance_metre_transforms
            .into_iter()
            .map(frame)
            .collect::<CliResult<Vec<_>>>()?;
        chain.push(frame(leaf.geometry_to_definition)?);
        let mut body = body.clone();
        body.id = BodyId(binding.body_id.clone());
        // Local proof only: use identical body topology in storey chart.
        // Standard final exchange attaches the original ordered factors.
        body.placement =
            RigidPlacement::try_from(storey.world_frame).map_err(|_| "invalid storey chart")?;
        factors.insert(body.id.clone(), chain);
        result.push(body);
    }
    if !actual.is_empty() {
        return Err("logical IFC mapping omitted actual native parts".into());
    }
    // Genuine loose cutter bodies are created by native commands in an
    // independent exchange checkpoint. They are not visible material parts.
    for o in &m.logical_openings {
        let id = &o.cutter_body_id;
        if !ids.insert(&id.0) {
            return Err("duplicate actual logical cutter".into());
        }
        let actual = session
            .body(&tomo_nurbs::brep::v2::command::EntityIdV2(id.0.clone()))
            .map_err(|e| e.to_string())?;
        let product = products.get(id.0.as_str())
            .ok_or("logical cutter geometry mapping missing")?;
        if product.class != tomo_cad::ifc4::Ifc4ElementClass::BuildingElementProxy {
            return Err("logical cutter local geometry check requires neutral proxy role".into());
        }
        let storey = storeys.get(product.storey_id.as_str())
            .ok_or("logical cutter storey missing")?;
        let mut local = actual.clone();
        local.placement = RigidPlacement::try_from(storey.world_frame)
            .map_err(|_| "invalid cutter storey chart")?;
        factors.insert(id.clone(), vec![actual.placement.frame()]);
        result.push(local);
    }
    Ok((result, factors))
}

pub(super) fn run_model(args: &[String]) -> CliResult<Value> {
    use std::collections::BTreeSet;
    use tomo_nurbs::brep::v2::BodyId;
    let x = ToolArgs::new(
        args,
        &["--mapping", "--out"],
        &[],
        "ifc export-model CHECKPOINT --mapping META.json --out NEW.ifc",
    )?;
    let output = Path::new(x.required("--out")?);
    if crate::scene::extension(output) != "ifc" {
        return Err("IFC model output requires .ifc".into());
    }
    match fs::symlink_metadata(output) {
        Ok(_) => return Err("exact output already exists; refusing to overwrite".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.to_string()),
    }
    let Unique(v) = {
        let text = read_limited_utf8(Path::new(x.required("--mapping")?), MAX_MODEL_MAPPING_BYTES)?;
        serde_json::from_str::<Unique>(&text).map_err(|e| e.to_string())?
    };
    if !v.is_object()
        || !named_model_n(&v["mapping"], 1, MAX_MODEL_OCCURRENCES)
        || !named_rows(&v["profiles"], MAX_MODEL_OCCURRENCES)
        || !named_rows(&v["openings"], MAX_MODEL_OCCURRENCES)
        || v.get("fills")
            .is_some_and(|f| !named_rows(f, MAX_MODEL_OCCURRENCES))
    {
        return Err(
            "IFC mixed model requires explicit bounded named occurrence profiles and openings"
                .into(),
        );
    }
    let m: ModelManifest = serde_json::from_value(v).map_err(|e| e.to_string())?;
    if m.schema != "tomo.ifc-exact-model-mapping/1" {
        return Err("unsupported mixed IFC mapping schema".into());
    }
    let session = crate::exact_io::load_selected_checkpoint_with_limit(
        x.path, tomo_cad::ifc4::MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES,
    )?;
    if m.expected_revision != session.revision() {
        return Err("IFC model revision mismatch".into());
    }
    if session.document_graph().is_some_and(|g| {
        !g.source_omissions.is_empty()
            || (!g.instances.is_empty() && m.source_occurrences.is_empty())
    }) {
        return Err(
            "complete IFC model requires explicit native occurrence paths and no source omissions"
                .into(),
        );
    }
    if m.logical_products.is_empty() && !m.logical_openings.is_empty() {
        return Err("logical openings require explicitly bound material products".into());
    }
    let (expanded, original_factors) = if m.logical_products.is_empty() {
        (
            resolve_block_exchange(&session, &m.source_occurrences)?,
            None,
        )
    } else {
        if !m.openings.is_empty() || !m.fills.is_empty() {
            return Err("factorized opening/filling relation not yet supported".into());
        }
        let (b, f) = resolve_factorized_exchange(&session, &m)?;
        (b, Some(f))
    };
    let expanded_bodies = expanded
        .iter()
        .map(|b| (b.id.0.as_str(), b))
        .collect::<std::collections::BTreeMap<_, _>>();
    let logical_cutter_ids: BTreeSet<_> = m.logical_openings.iter().map(|o| o.cutter_body_id.0.as_str()).collect();
    if session.entities().any(|(id, _)| {
        expanded_bodies.contains_key(id.0.as_str()) && !logical_cutter_ids.contains(id.0.as_str())
    }) {
        return Err("IFC occurrence exchange id collides with a live source body".into());
    }
    let lookup = |id: &str| -> CliResult<&tomo_nurbs::brep::v2::BrepBodyV2> {
        if let Some(b) = expanded_bodies.get(id) {
            return Ok(*b);
        }
        session
            .body(&EntityIdV2(id.into()))
            .map_err(|e| e.to_string())
    };
    let mut selected = BTreeSet::new();
    let mut bodies = Vec::with_capacity(m.mapping.occurrences.len());
    for p in &m.mapping.occurrences {
        if !selected.insert(p.body_id.0.clone()) {
            return Err("duplicate source occurrence".into());
        }
        bodies.push(lookup(&p.body_id.0)?);
    }
    let mut openings = vec![];
    for p in &m.openings {
        if !selected.insert(p.opening_body_id.clone()) {
            return Err("opening cutter must be separate unique source geometry".into());
        }
        openings.push(tomo_cad::ifc4::Ifc4Opening {
            host_body_id: BodyId(p.host_body_id.clone()),
            predefined_type: p.predefined_type,
            uuid: p.uuid.clone(),
            name: p.name.clone(),
            relation_uuid: p.relation_uuid.clone(),
            body: lookup(&p.opening_body_id)?,
        });
    }
    let live = session
        .entities()
        .map(|(id, _)| id.0.clone())
        .chain(expanded.iter().map(|b| b.id.0.clone()))
        .collect::<BTreeSet<_>>();
    if live != selected {
        return Err(
            "mixed IFC requires exact coverage of source checkpoint; no unbound body".into(),
        );
    }
    let logical_opening_proof = if m.logical_openings.is_empty() {
        vec![]
    } else {
        tomo_cad::ifc4::verify_logical_net_openings(
            &bodies,
            original_factors
                .as_ref()
                .ok_or("actual factorized opening source missing")?,
            &m.logical_products,
            &m.logical_openings,
        )
        .map_err(|e| e.to_string())?
    };
    let result = tomo_cad::ifc4::write_ifc4_mixed_with_fills(
        &m.mapping,
        &bodies,
        &m.profiles,
        &openings,
        &m.fills,
    )
    .map_err(|e| e.to_string())?;
    if result.text.is_empty() || result.text.len() > MAX_IFC_BYTES {
        return Err("IFC output byte cap".into());
    }
    // Native geometry has already provided the complete local exchange
    // certificate. Retain only the counts for the independent cold proof;
    // do not keep the live session and all per-occurrence B-Rep clones while
    // parsing a second complete representation of the IFC.
    let local_body_count = bodies.len();
    let local_opening_count = openings.len();
    let flat = expanded.is_empty();
    drop(bodies);
    drop(openings);
    drop(expanded_bodies);
    drop(expanded);
    drop(session);
    let planar_profile = m
        .profiles
        .iter()
        .any(|p| p.profile == tomo_cad::ifc4::Ifc4OccurrenceProfile::PlanarFacets);
    let analytic_profile=m.profiles.iter().any(|p|p.profile==tomo_cad::ifc4::Ifc4OccurrenceProfile::AnalyticSweep);
    let cold = if analytic_profile {tomo_cad::ifc4::read_ifc_local_file(&result.text).map(|(_,v,_)|v)} else if planar_profile {
        tomo_cad::ifc4::read_ifc4_planar_exchange(&result.text)
    } else {
        tomo_cad::ifc4::read_ifc4(&result.text)
    }
    .map_err(|e| format!("mixed IFC cold admission: {e}"))?;
    if cold.bodies.len() != local_body_count
        || cold.openings.len() != local_opening_count
        || cold.openings.iter().filter(|o| o.filling.is_some()).count() != m.fills.len()
    {
        return Err("mixed IFC cold source occupancy mismatch".into());
    }
    drop(cold);
    if let Some(factors) = original_factors {
        let (text, count) = tomo_cad::ifc4::compose_factorized_logical_exchange_with_openings(
            &result,
            &m.mapping,
            &factors,
            &m.logical_products,
            &m.logical_openings,
        )
        .map_err(|e| e.to_string())?;
        if text.is_empty() || text.len() > MAX_IFC_BYTES {
            return Err("IFC output byte cap".into());
        }
        publish_new(output, text.as_bytes())?;
        return Ok(
            json!({"ok":true,"command":"ifc export-model","scope":"explicit_factorized_logical_native_occurrences","complete_scene_export":true,
            "native_part_local_geometry_cold_verified":true,"final_standard_syntax_verified":true,"final_native_editable_import_verified":false,
            "logical_product_count":count,"native_part_count":result.occurrences.len()-m.logical_openings.len(),"logical_products":m.logical_products,
            "opening_cutter_count":m.logical_openings.len(),"logical_openings":m.logical_openings,"logical_net_opening_proof":logical_opening_proof,
            "source_occurrences":m.source_occurrences,"original_ordered_factors":factors,"bytes":text.len(),"out":output}),
        );
    }
    publish_new(output, result.text.as_bytes())?;
    Ok(
        json!({"ok":true,"command":"ifc export-model","scope":if flat{"explicit_complete_flat_model"}else{"explicit_complete_native_occurrences"},"complete_scene_export":true,"occurrences":result.occurrences,"source_occurrences":m.source_occurrences,"opening_count":local_opening_count,"filling_count":m.fills.len(),"bytes":result.text.len(),"out":output}),
    )
}
