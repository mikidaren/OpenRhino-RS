//! Native IFC admission. Keep semantic provenance and native checkpoint in
//! one atomically published bundle. Extraction replays the bounded SPF source
//! and compares the complete derived archive, rather than trusting a sidecar.
use crate::{
    exact_io::{publish_new, read_limited_utf8, MAX_EXACT_READ_BYTES},
    named_json::Unique,
    scene::CliResult,
};
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};
use tomo_cad::ifc4::{ifc_guid, read_ifc4, read_ifc_native_source, Ifc4Import, IfcSourceSchema};
use tomo_nurbs::brep::v2::{command::EntityIdV2, session::KernelSessionV2};

const BUNDLE_SCHEMA: &str = "tomo.ifc-import/1";
pub(crate) const MCP_SCHEMA: &str = "tomo.ifc-import-request/1";
pub(crate) const MCP_TOOL: &str = "tomo3d_ifc_import";
const MAX_SPF_BYTES: usize = tomo_cad::ifc4::MAX_IFC4_SPF_BYTES;
// The IFC source is preserved inside JSON; escaping ASCII SPF can at most
// double normal source bytes, and the independently bounded checkpoint also
// needs room. Keep the bundle bounded without the old 1 MiB intake mismatch.
const MAX_BUNDLE_BYTES: usize = 96 * 1024 * 1024;
const MAX_BODIES: usize = 64;
const MAX_MCP_SPF_BYTES: usize = 48 * 1024;

fn check_input_len(text: &str) -> CliResult<()> {
    if text.is_empty() || text.len() > MAX_SPF_BYTES {
        return Err("IFC SPF input exceeds byte budget or is empty".into());
    }
    Ok(())
}

// Existing transcode and inline MCP contracts are still IFC4-only.
pub(crate) fn build_bundle(text: &str) -> CliResult<Value> {
    check_input_len(text)?;
    let imported = read_ifc4(text).map_err(|e| e.to_string())?;
    bundle_from_import(text, IfcSourceSchema::Ifc4, imported)
}

fn build_file_bundle(text: &str) -> CliResult<Value> {
    check_input_len(text)?;
    let (schema, imported) = read_ifc_native_source(text).map_err(|e| e.to_string())?;
    bundle_from_import(text, schema, imported)
}

fn bundle_from_import(
    text: &str,
    schema: IfcSourceSchema,
    mut imported: Ifc4Import,
) -> CliResult<Value> {
    let namespace = schema.identity_namespace();
    if imported.bodies.is_empty() || imported.bodies.len() > MAX_BODIES {
        return Err("IFC import exceeds body budget or contains no bodies".into());
    }
    let mut ids = BTreeSet::new();
    for body in &imported.bodies {
        if !ids.insert(body.id.0.clone()) {
            return Err("IFC native importer returned duplicate body identity".into());
        }
    }
    let mut mapped = BTreeSet::new();
    let mut guids = BTreeSet::new();
    let mut products = Vec::new();
    let mut requested_quantities = std::collections::BTreeMap::new();
    for occurrence in &imported.model.occurrences {
        let id = &occurrence.body_id.0;
        let guid = ifc_guid(&occurrence.uuid).map_err(|e| e.to_string())?;
        if *id != format!("{namespace}:{guid}")
            || !ids.contains(id)
            || !mapped.insert(id.clone())
            || !guids.insert(guid.clone())
        {
            return Err(
                "IFC imported semantic occurrence and body identity do not reconcile".into(),
            );
        }
        products.push(json!({"global_id":guid,"body_id":id}));
        if let Some(q) = &occurrence.quantity {
            requested_quantities.insert(id.clone(), (q.volume, q.surface_area));
        }
    }
    products.sort_by(|a, b| a["global_id"].as_str().cmp(&b["global_id"].as_str()));
    if mapped != ids {
        return Err("IFC imported bodies and semantic occurrence inventory differ".into());
    }
    // Opening cutter IDs are provenance only, not live material products.
    // The importer must already have cut and certified the host geometry.
    let mut opening_hosts = BTreeSet::new();
    for opening in &imported.openings {
        let opening_guid = ifc_guid(&opening.opening_uuid).map_err(|e| e.to_string())?;
        let host_guid = ifc_guid(&opening.host_uuid).map_err(|e| e.to_string())?;
        let relation_guid = ifc_guid(&opening.relation_uuid).map_err(|e| e.to_string())?;
        if opening.host_body_id.0 != format!("{namespace}:{host_guid}")
            || opening.opening_body_id.0 != format!("{namespace}:{opening_guid}")
            || opening.gross_body.id != opening.host_body_id
            || opening.opening_body.id != opening.opening_body_id
            || !ids.contains(&opening.host_body_id.0)
            || ids.contains(&opening.opening_body_id.0)
            || !opening_hosts.insert(opening.host_body_id.0.clone())
            || !guids.insert(opening_guid)
            || !guids.insert(relation_guid)
            || [
                opening.gross_volume_m3,
                opening.removed_volume_m3,
                opening.net_volume_m3,
            ]
            .into_iter()
            .any(|v| !v.is_finite() || v <= 0.)
            || opening.removed_volume_m3 >= opening.gross_volume_m3
            || opening.net_volume_m3 >= opening.gross_volume_m3
            || opening.gross_volume_m3 - opening.removed_volume_m3 != opening.net_volume_m3
        {
            return Err("IFC opening provenance does not reconcile with the cut host".into());
        }
    }
    let mut reported_quantities = BTreeSet::new();
    for q in &imported.quantities {
        let expected = requested_quantities
            .get(&q.body_id.0)
            .ok_or("IFC unexpected quantity evidence")?;
        if !reported_quantities.insert(q.body_id.0.clone())
            || (
                q.source_volume_m3.is_some(),
                q.source_surface_area_m2.is_some(),
            ) != *expected
            || (
                q.native_volume_m3.is_some(),
                q.native_surface_area_m2.is_some(),
            ) != *expected
            || !matches!(
                q.method,
                "exact_binary64" | "canonical_15_significant_decimal"
            )
            || [
                q.source_volume_m3,
                q.source_surface_area_m2,
                q.native_volume_m3,
                q.native_surface_area_m2,
            ]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite() || v <= 0.)
        {
            return Err("IFC imported quantity evidence does not reconcile".into());
        }
    }
    if reported_quantities.len() != requested_quantities.len() {
        return Err("IFC imported quantity evidence is incomplete".into());
    }
    let mut session = KernelSessionV2::new("cli-native-ifc-import").map_err(|e| e.to_string())?;
    session
        .import_bodies_atomic_at(0, imported.bodies)
        .map_err(|e| e.to_string())?;
    let checkpoint = session
        .export_checkpoint_json()
        .map_err(|e| e.to_string())?;
    if checkpoint.len() > MAX_EXACT_READ_BYTES {
        return Err("IFC native checkpoint exceeds byte budget".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("cli-ifc-cold", &checkpoint)
        .map_err(|e| e.to_string())?;
    if cold.revision() != session.revision()
        || cold.history_depths() != session.history_depths()
        || !cold.entities().eq(session.entities())
        || cold.document_graph() != session.document_graph()
        || cold.export_checkpoint_json().map_err(|e| e.to_string())? != checkpoint
    {
        return Err("IFC native checkpoint failed exact cold roundtrip".into());
    }
    for id in &ids {
        cold.body(&EntityIdV2(id.clone()))
            .map_err(|e| e.to_string())?;
    }
    imported
        .quantities
        .sort_by(|a, b| a.body_id.cmp(&b.body_id));
    imported
        .openings
        .sort_by(|a, b| a.opening_uuid.cmp(&b.opening_uuid));
    let bundle = json!({"schema":BUNDLE_SCHEMA,"source_format":schema.name(),"source_spf":text,
        "checkpoint":checkpoint, "revision":cold.revision(),"body_count":ids.len(),
        "model":imported.model,"openings":imported.openings,"quantities":imported.quantities,"source_products":products,
        "binding":"cold_reparse_complete_source_and_checkpoint",
        "editable_geometry_requires_explicit_checkpoint_extraction":true});
    if serde_json::to_vec(&bundle)
        .map_err(|e| e.to_string())?
        .len()
        > MAX_BUNDLE_BYTES
    {
        return Err("IFC import bundle exceeds byte budget".into());
    }
    Ok(bundle)
}

fn reconcile(bundle: &Value) -> CliResult<()> {
    if bundle["schema"].as_str() != Some(BUNDLE_SCHEMA) {
        return Err("unsupported IFC import bundle schema".into());
    }
    let text = bundle["source_spf"]
        .as_str()
        .ok_or("IFC bundle needs source SPF text")?;
    let canonical = build_file_bundle(text)?;
    if &canonical != bundle {
        return Err("IFC bundle source, metadata and native checkpoint do not reconcile".into());
    }
    Ok(())
}

// Re-export verifies the exact native representation and source semantics,
// not IFC row ordinals (which are deliberately fresh in the new SPF file).
fn semantic_signature(model: &tomo_cad::ifc4::Ifc4Model) -> CliResult<Value> {
    let spatial: std::collections::BTreeMap<_, _> =
        model.spatial.iter().map(|r| (&r.id, &r.uuid)).collect();
    let materials: std::collections::BTreeMap<_, _> =
        model.materials.iter().map(|r| (&r.id, &r.name)).collect();
    let mut spaces = std::collections::BTreeMap::new();
    for r in &model.spatial {
        let parent = if r.parent_id == model.project.id {
            &model.project.uuid
        } else {
            *spatial
                .get(&r.parent_id)
                .ok_or("IFC missing spatial parent")?
        };
        spaces.insert(&r.uuid,json!({"name":r.name,"kind":r.kind,"parent":parent,"aggregation_uuid":r.aggregation_uuid,"world_frame":r.world_frame}));
    }
    let mut products = std::collections::BTreeMap::new();
    for r in &model.occurrences {
        let material = r
            .material
            .as_ref()
            .map(|m| {
                materials
                    .get(&m.material_id)
                    .map(|name| json!({"name":name,"relation_uuid":m.relation_uuid}))
                    .ok_or("IFC missing material")
            })
            .transpose()?;
        products.insert(&r.uuid,json!({"body_id":r.body_id,"name":r.name,"class":r.class,
            "storey":spatial.get(&r.storey_id).ok_or("IFC missing storey")?,"containment_uuid":r.containment_uuid,
            "material":material,"quantity":r.quantity,"layer":r.layer.as_ref().map(|l|json!({"name":l.name,"identifier":l.identifier}))}));
    }
    Ok(
        json!({"project":{"uuid":model.project.uuid,"name":model.project.name},"spatial":spaces,"products":products}),
    )
}

fn body_signature(b: &tomo_nurbs::brep::v2::BrepBodyV2) -> CliResult<Value> {
    use tomo_nurbs::brep::v2::{Curve3D, Orientation, Surface3D};
    let p = |v: tomo_geom::Vec3| -> Value {
        let n = |x: f64| if x == 0. { 0. } else { x };
        json!([n(v.x), n(v.y), n(v.z)])
    };
    let vertices: std::collections::BTreeMap<_, _> =
        b.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let edges: std::collections::BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let loops: std::collections::BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: std::collections::BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut faces = Vec::new();
    for f in &b.faces {
        let support = match &f.surface {
            Surface3D::Plane { frame } => {
                json!({"plane_normal":p(if f.orientation==Orientation::Forward{frame.normal}else{-frame.normal})})
            }
            _ => json!({"surface":f.surface,"domain":f.domain,"orientation":f.orientation}),
        };
        let ring = |lid: &tomo_nurbs::brep::v2::LoopId| -> CliResult<String> {
            let l = loops.get(lid).ok_or("missing IFC loop")?;
            let mut items = Vec::new();
            for cid in &l.coedges {
                let c = coedges.get(cid).ok_or("missing IFC coedge")?;
                let e = edges.get(&c.edge).ok_or("missing IFC edge")?;
                let (a, z) = if c.orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                let ends = [
                    p(*vertices.get(a).ok_or("missing IFC vertex")?),
                    p(*vertices.get(z).ok_or("missing IFC vertex")?),
                ];
                let value = if matches!(e.curve, Curve3D::Line { .. }) {
                    json!({"line":ends})
                } else {
                    json!({"ends":ends,"curve":e.curve,"domain":e.domain,"sense":c.orientation})
                };
                items.push(value.to_string());
            }
            let n = items.len();
            if n == 0 {
                return Err("empty IFC loop".into());
            }
            (0..n)
                .map(|i| {
                    (0..n)
                        .map(|j| items[(i + j) % n].as_str())
                        .collect::<Vec<_>>()
                        .join("|")
                })
                .min()
                .ok_or("empty IFC loop".into())
        };
        let outer = f.outer_loop.as_ref().map(ring).transpose()?;
        let mut inner = f
            .inner_loops
            .iter()
            .map(ring)
            .collect::<CliResult<Vec<_>>>()?;
        inner.sort();
        faces.push(json!({"support":support,"outer":outer,"inner":inner}).to_string());
    }
    faces.sort();
    Ok(
        json!({"body_id":b.id,"placement":b.placement.frame(),"faces":faces,
        "topology":[b.shells.len(),b.faces.len(),b.loops.len(),b.coedges.len(),b.edges.len(),b.vertices.len()]}),
    )
}

pub(crate) fn reexport(bundle: &Value) -> CliResult<(String, &'static str)> {
    use tomo_cad::ifc4::{
        read_ifc4, write_ifc4, write_ifc4_mixed, write_ifc4_with_advanced,
        write_ifc4_with_cardinal_facets, write_ifc4_with_openings, Ifc4Error, Ifc4GeometryKind,
        Ifc4OccurrenceProfile, Ifc4Opening, Ifc4ProfileBinding,
    };
    reconcile(bundle)?;
    if bundle["source_format"] != "IFC4" {
        return Err(
            "IFC2X3 re-export is not certified; the original SPF is retained in the bundle".into(),
        );
    }
    let original = read_ifc4(bundle["source_spf"].as_str().ok_or("missing IFC source")?)
        .map_err(|e| e.to_string())?;
    let mut bodies = original.bodies.iter().collect::<Vec<_>>();
    let mut openings = Vec::new();
    for opening in &original.openings {
        let host = bodies
            .iter_mut()
            .find(|b| b.id == opening.host_body_id)
            .ok_or("missing IFC gross host")?;
        *host = &opening.gross_body;
        openings.push(Ifc4Opening {
            host_body_id: opening.host_body_id.clone(),
            predefined_type: opening.predefined_type,
            uuid: opening.opening_uuid.clone(),
            name: opening.name.clone(),
            relation_uuid: opening.relation_uuid.clone(),
            body: &opening.opening_body,
        });
    }
    let any_advanced = original
        .geometry_kinds
        .iter()
        .any(|(_, k)| *k == Ifc4GeometryKind::AdvancedBrep);
    let mixed = any_advanced
        && (!openings.is_empty()
            || original
                .geometry_kinds
                .iter()
                .any(|(_, k)| *k != Ifc4GeometryKind::AdvancedBrep));
    let (export, profile) = if mixed {
        // The per-body profile is derived from actually parsed source IFC
        // representation kinds, not the shape's guessed semantic class.
        let profiles = original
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
        (
            write_ifc4_mixed(&original.model, &bodies, &profiles, &openings)
                .map_err(|e| e.to_string())?,
            "explicit_mixed_source_profiles",
        )
    } else if !openings.is_empty() {
        (
            write_ifc4_with_openings(&original.model, &bodies, &openings)
                .map_err(|e| e.to_string())?,
            "gross_host_and_void",
        )
    } else {
        match write_ifc4(&original.model, &bodies) {
            Ok(r) => (r, "strict_default"),
            Err(Ifc4Error::Unsupported(_)) => {
                match write_ifc4_with_cardinal_facets(&original.model, &bodies) {
                    Ok(r) => (r, "cardinal_facets"),
                    Err(Ifc4Error::Unsupported(_)) => (
                        write_ifc4_with_advanced(&original.model, &bodies)
                            .map_err(|e| e.to_string())?,
                        "advanced_brep",
                    ),
                    Err(e) => return Err(e.to_string()),
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    if export.text.is_empty() || export.text.len() > MAX_SPF_BYTES {
        return Err("IFC re-export output exceeds supported cold-reimport byte budget".into());
    }
    let returned =
        read_ifc4(&export.text).map_err(|e| format!("IFC re-export cold reimport: {e}"))?;
    if semantic_signature(&original.model)? != semantic_signature(&returned.model)?
        || original.bodies.len() != returned.bodies.len()
        || original.openings.len() != returned.openings.len()
        || original.quantities.len() != returned.quantities.len()
    {
        return Err("IFC re-export did not retain complete supported semantic inventory".into());
    }
    for before in &original.bodies {
        let after = returned
            .bodies
            .iter()
            .find(|b| b.id == before.id)
            .ok_or("IFC re-export lost live body")?;
        if body_signature(before)? != body_signature(after)? {
            return Err("IFC re-export exact body signature changed".into());
        }
    }
    for before in &original.openings {
        let after = returned
            .openings
            .iter()
            .find(|o| o.opening_uuid == before.opening_uuid)
            .ok_or("IFC re-export lost opening")?;
        if before.host_uuid != after.host_uuid
            || before.relation_uuid != after.relation_uuid
            || before.name != after.name
            || before.predefined_type != after.predefined_type
            || before.gross_volume_m3 != after.gross_volume_m3
            || before.removed_volume_m3 != after.removed_volume_m3
            || before.net_volume_m3 != after.net_volume_m3
            || body_signature(&before.gross_body)? != body_signature(&after.gross_body)?
            || body_signature(&before.opening_body)? != body_signature(&after.opening_body)?
        {
            return Err("IFC re-export lost exact gross or void binding".into());
        }
    }
    for before in &original.quantities {
        let after = returned
            .quantities
            .iter()
            .find(|q| q.body_id == before.body_id)
            .ok_or("IFC re-export lost quantity")?;
        if before.native_volume_m3 != after.native_volume_m3
            || before.native_surface_area_m2 != after.native_surface_area_m2
        {
            return Err("IFC re-export native quantity changed".into());
        }
    }
    Ok((export.text, profile))
}

fn output_path<'a>(value: &'a str, extension: &str) -> CliResult<&'a Path> {
    let path = Path::new(value);
    if crate::scene::extension(path) != extension {
        return Err(format!("IFC output requires a .{extension} file"));
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err("exact output already exists; refusing to overwrite".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Err(e) => Err(format!("cannot inspect IFC output path: {e}")),
    }
}

fn read_import_bundle(input: &Path) -> CliResult<Value> {
    let text = read_limited_utf8(input, MAX_BUNDLE_BYTES)?;
    let Unique(bundle) = serde_json::from_str(&text)
        .map_err(|e| format!("invalid IFC import bundle: {e}"))?;
    Ok(bundle)
}

/// Join a detached, unedited native checkpoint back to its original verified
/// IFC semantics. Matching an ID is not enough: native edits can retain the
/// same BodyId. Never infer that an edited checkpoint has these IFC semantics.
fn verify_checkpoint(input: &Path, checkpoint: &Path) -> CliResult<Value> {
    if crate::scene::extension(input) != "json" || crate::scene::extension(checkpoint) != "json" {
        return Err("IFC verification requires a .json import bundle and a .json checkpoint".into());
    }
    let bundle = read_import_bundle(input)?;
    let extracted = read_limited_utf8(checkpoint, MAX_EXACT_READ_BYTES)?;
    if bundle["checkpoint"].as_str() != Some(extracted.as_str()) {
        return Err("IFC checkpoint differs from the original bundle; edited or different checkpoints do not inherit its binding".into());
    }
    reconcile(&bundle)?;
    Ok(json!({
        "ok":true, "command":"ifc verify-checkpoint", "schema":BUNDLE_SCHEMA,
        "body_count":bundle["body_count"], "revision":bundle["revision"],
        "source_products":bundle["source_products"], "model":bundle["model"],
        "checkpoint_matches_source_bundle":true, "binding_scope":"original_unedited_checkpoint",
        "editable_ifc_semantics":false, "geometry_only_checkpoint":true,
    }))
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let [action, input, flag, out] = args else {
        return Err("usage: tomo3d ifc import <source.ifc> --out <new-bundle.json>; tomo3d ifc checkpoint <bundle.json> --out <new-checkpoint.json>; tomo3d ifc verify-checkpoint <bundle.json> --checkpoint <checkpoint.json>; tomo3d ifc re-export <bundle.json> --out <new.ifc>".into());
    };
    if flag != (if action == "verify-checkpoint" { "--checkpoint" } else { "--out" })
        || input.is_empty()
        || input.starts_with("--")
        || out.is_empty()
        || out.starts_with("--")
    {
        return Err("IFC route requires a valid input and explicit --out or --checkpoint path".into());
    }
    let input = Path::new(input);
    if action == "verify-checkpoint" {
        return verify_checkpoint(input, Path::new(out));
    }
    let output = output_path(out, if action == "re-export" { "ifc" } else { "json" })?;
    match action.as_str() {
        "import" => {
            if crate::scene::extension(input) != "ifc" {
                return Err("native IFC import requires an .ifc input".into());
            }
            let text = read_limited_utf8(input, MAX_SPF_BYTES)?;
            let bundle = build_file_bundle(&text)?;
            let bytes = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
            publish_new(output, &bytes)?;
            let mut receipt = json!({"ok":true,"command":"ifc import","schema":BUNDLE_SCHEMA,"out":output,
                "body_count":bundle["body_count"],"revision":bundle["revision"],"source_products":bundle["source_products"],"bytes":bytes.len(),
                "semantic_metadata_retained":true,"native_checkpoint_embedded":true});
            if bundle["source_format"] == "IFC2X3" {
                receipt["source_format"] = bundle["source_format"].clone();
                receipt["owner_history_retained_in_source_spf"] = json!(true);
            }
            Ok(receipt)
        }
        "checkpoint" => {
            if crate::scene::extension(input) != "json" {
                return Err("IFC extraction requires a .json import bundle".into());
            }
            let bundle = read_import_bundle(input)?;
            reconcile(&bundle)?;
            let checkpoint = bundle["checkpoint"]
                .as_str()
                .ok_or("IFC bundle checkpoint is absent")?;
            publish_new(output, checkpoint.as_bytes())?;
            Ok(
                json!({"ok":true,"command":"ifc checkpoint","out":output,"body_count":bundle["body_count"],"revision":bundle["revision"],
                "source_products":bundle["source_products"],
                "geometry_only_extraction":true,"semantic_metadata_remains_in_original_bundle":true}),
            )
        }
        "re-export" => {
            if crate::scene::extension(input) != "json" {
                return Err("IFC re-export requires a .json import bundle".into());
            }
            let bundle = read_import_bundle(input)?;
            let (spf, profile) = reexport(&bundle)?;
            publish_new(output, spf.as_bytes())?;
            Ok(
                json!({"ok":true,"command":"ifc re-export","out":output,"geometry_profile":profile,"body_count":bundle["body_count"],
                "opening_count":bundle["openings"].as_array().map(Vec::len),"source_products":bundle["source_products"],"bytes":spf.len(),
                "cold_reimport_verified":true,"original_bundle_unchanged":true,
                "quantity_values_recomputed_from_certified_native":true,"original_source_quantity_values_retained_in_bundle":true}),
            )
        }
        _ => Err("unknown IFC action: expected import, checkpoint, verify-checkpoint or re-export".into()),
    }
}

pub(crate) fn mcp_descriptor() -> Value {
    json!({"name":MCP_TOOL,"description":"Read bounded inline IFC4 SPF into a source-bound exact checkpoint and semantic metadata bundle. No paths, no filesystem writes, no persistent session.",
        "inputSchema":{"type":"object","required":["schema","spf"],"additionalProperties":false,
            "properties":{"schema":{"const":MCP_SCHEMA,"type":"string"},"spf":{"type":"string","minLength":1,"maxLength":MAX_MCP_SPF_BYTES}}}})
}

pub(crate) fn mcp_import(arguments: &Value) -> Result<Value, &'static str> {
    let fields = arguments.as_object().ok_or("invalid_parameters")?;
    if fields.len() != 2 || fields.get("schema").and_then(Value::as_str) != Some(MCP_SCHEMA) {
        return Err("invalid_parameters");
    }
    let spf = fields
        .get("spf")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= MAX_MCP_SPF_BYTES)
        .ok_or("invalid_parameters")?;
    Ok(match build_bundle(spf) {
        Ok(bundle) => json!({"schema":BUNDLE_SCHEMA,"status":"ok","bundle":bundle}),
        Err(error) => json!({"schema":BUNDLE_SCHEMA,"status":"error","error":error}),
    })
}
