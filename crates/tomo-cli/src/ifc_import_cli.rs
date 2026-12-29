//! Native IFC admission. Keep semantic provenance and native checkpoint in
//! one atomically published bundle. Extraction replays the bounded SPF source
//! and compares the complete derived archive, rather than trusting a sidecar.
use crate::{
    arch_paths::{publication_message, publish_new_file_with},
    exact_io::{publish_new, read_limited_utf8},
    named_json::Unique,
    scene::CliResult,
};
use serde::{Serialize, Serializer, ser::{Error as _, SerializeMap, SerializeSeq}};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::{self, BufWriter, Write},
    path::Path,
};
use tomo_cad::ifc4::{
    prepare_ifc4_source, prepare_ifc_local_file_source, Ifc4Model, IfcNativeSource,
    IFC_SOURCE_BUNDLE_SCHEMA as BUNDLE_SCHEMA, MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES,
};

pub(crate) const MCP_SCHEMA: &str = "tomo.ifc-import-request/1";
pub(crate) const MCP_TOOL: &str = "tomo3d_ifc_import";
const MAX_SPF_BYTES: usize = tomo_cad::ifc4::MAX_IFC4_SPF_BYTES;
// The local bundle carries two JSON-escaped, independently bounded files,
// plus the semantic inventory. Inline MCP's transport stays unchanged.
const MAX_INLINE_BUNDLE_BYTES: usize = 96 * 1024 * 1024;
const MAX_BUNDLE_BYTES: usize =
    2 * MAX_SPF_BYTES + 2 * MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES + 64 * 1024 * 1024;
const MAX_MCP_SPF_BYTES: usize = 48 * 1024;

// Existing transcode and inline MCP contracts are still IFC4-only.
pub(crate) fn build_bundle(text: &str) -> CliResult<Value> {
    let source = prepare_ifc4_source(text).map_err(|e| e.to_string())?;
    bundle_value(&source)
}

fn bundle_value(source: &IfcNativeSource<'_>) -> CliResult<Value> {
    let bundle = serde_json::to_value(source).map_err(|e| e.to_string())?;
    if serde_json::to_vec(&bundle)
        .map_err(|e| e.to_string())?
        .len()
        > MAX_INLINE_BUNDLE_BYTES
    {
        return Err("IFC import bundle exceeds byte budget".into());
    }
    Ok(bundle)
}

struct BoundedBundleWriter<W> {
    inner: W,
    bytes: usize,
}

impl<W: Write> Write for BoundedBundleWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > MAX_BUNDLE_BYTES - self.bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "IFC import bundle exceeds byte budget",
            ));
        }
        let n = self.inner.write(buf)?;
        self.bytes += n;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

// The previous CLI published a serde_json::Value, whose object keys are
// recursively sorted. Keep that byte contract, but only canonicalize one
// semantic row at a time; never clone the escaped source or checkpoint.
struct CanonicalRow<'a, T>(&'a T);
impl<T: Serialize> Serialize for CanonicalRow<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serde_json::to_value(self.0)
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

struct CanonicalRows<'a, T>(&'a [T]);
impl<T: Serialize> Serialize for CanonicalRows<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for row in self.0 {
            seq.serialize_element(&CanonicalRow(row))?;
        }
        seq.end()
    }
}

struct CanonicalModel<'a>(&'a Ifc4Model);
impl Serialize for CanonicalModel<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(4 + usize::from(!self.0.assemblies.is_empty())))?;
        if !self.0.assemblies.is_empty() {
            map.serialize_entry("assemblies", &CanonicalRows(&self.0.assemblies))?;
        }
        map.serialize_entry("materials", &CanonicalRows(&self.0.materials))?;
        map.serialize_entry("occurrences", &CanonicalRows(&self.0.occurrences))?;
        map.serialize_entry("project", &CanonicalRow(&self.0.project))?;
        map.serialize_entry("spatial", &CanonicalRows(&self.0.spatial))?;
        map.end()
    }
}

struct CanonicalIfcSource<'a, 'source>(&'a IfcNativeSource<'source>);
impl Serialize for CanonicalIfcSource<'_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let source = self.0;
        let mut map = serializer.serialize_map(Some(
            12 + usize::from(!source.source_label_sets().is_empty())
                + usize::from(!source.source_metadata_rows().is_empty())
                + usize::from(source.engineering_geometry_tolerance_m().is_some())
                + usize::from(source.source_precision_m().is_some())
                + usize::from(source.source_length_factor_m().is_some()),
        ))?;
        map.serialize_entry("binding", source.binding())?;
        map.serialize_entry("body_count", &source.body_count())?;
        map.serialize_entry("checkpoint", source.checkpoint())?;
        map.serialize_entry(
            "editable_geometry_requires_explicit_checkpoint_extraction",
            &source.editable_geometry_requires_explicit_checkpoint_extraction(),
        )?;
        if let Some(tolerance) = source.engineering_geometry_tolerance_m() {
            map.serialize_entry("engineering_geometry_tolerance_m", &tolerance)?;
        }
        map.serialize_entry("model", &CanonicalModel(source.model()))?;
        map.serialize_entry("openings", &CanonicalRows(source.openings()))?;
        map.serialize_entry("quantities", &CanonicalRows(source.quantities()))?;
        map.serialize_entry("revision", &source.revision())?;
        map.serialize_entry("schema", BUNDLE_SCHEMA)?;
        map.serialize_entry("source_format", &source.source_format())?;
        if !source.source_label_sets().is_empty() {
            map.serialize_entry("source_label_sets", &CanonicalRows(source.source_label_sets()))?;
        }
        if let Some(factor) = source.source_length_factor_m() { map.serialize_entry("source_length_factor_m", &factor)?; }
        if !source.source_metadata_rows().is_empty() {
            map.serialize_entry("source_metadata_rows", &CanonicalRows(source.source_metadata_rows()))?;
        }
        if let Some(precision) = source.source_precision_m() { map.serialize_entry("source_precision_m", &precision)?; }
        map.serialize_entry("source_products", &CanonicalRows(source.source_products()))?;
        map.serialize_entry("source_spf", source.source_spf())?;
        map.end()
    }
}

fn publish_bundle(output: &Path, source: &IfcNativeSource<'_>) -> CliResult<usize> {
    let mut bytes = 0;
    publish_new_file_with(output, |file| {
        let mut writer = BoundedBundleWriter {
            inner: BufWriter::with_capacity(256 * 1024, file),
            bytes: 0,
        };
        // Stream the certified source and checkpoint without making a JSON
        // Value clone or a second envelope-sized encoded byte buffer.
        serde_json::to_writer(&mut writer, &CanonicalIfcSource(source)).map_err(io::Error::from)?;
        writer.flush()?;
        bytes = writer.bytes;
        Ok(())
    })
    .map_err(publication_message)?;
    Ok(bytes)
}

#[derive(Serialize)]
struct FactorizedBundle<'a> {
    schema: &'static str,
    source_format: &'static str,
    source_spf: &'a str,
    native: &'a tomo_cad::ifc4::FactorizedIfcDocument,
}

fn publish_factorized_bundle(output: &Path, source: &str, native: &tomo_cad::ifc4::FactorizedIfcDocument) -> CliResult<usize> {
    if native.checkpoint.len() > MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES {
        return Err("factorized IFC native checkpoint exceeds supported local byte budget".into());
    }
    let bundle=FactorizedBundle{schema:"tomo.ifc-factorized-import/1",source_format:"IFC4",source_spf:source,native};
    let mut bytes=0;
    publish_new_file_with(output,|file|{
        let mut writer=BoundedBundleWriter{inner:BufWriter::with_capacity(256*1024,file),bytes:0};
        serde_json::to_writer(&mut writer,&bundle).map_err(io::Error::from)?;
        writer.flush()?;
        bytes=writer.bytes;
        Ok(())
    }).map_err(publication_message)?;
    Ok(bytes)
}

fn factorized_matches_bundle(native: &tomo_cad::ifc4::FactorizedIfcDocument, stored: &Value) -> CliResult<bool> {
    let Some(map)=stored.as_object() else {return Ok(false)};
    if map.len()!=7 || stored["checkpoint"].as_str()!=Some(native.checkpoint.as_str())
        || stored["revision"].as_u64()!=Some(native.revision)
        || stored["leaf_body_count"].as_u64()!=Some(native.leaf_body_count as u64) {
        return Ok(false);
    }
    // Compare actual semantic metadata without cloning the checkpoint string.
    Ok(stored["semantic_source_model"]==serde_json::to_value(&native.semantic_source_model).map_err(|e|e.to_string())?
        && stored["products"]==serde_json::to_value(&native.products).map_err(|e|e.to_string())?
        && stored["openings"]==serde_json::to_value(&native.openings).map_err(|e|e.to_string())?
        && stored["opening_net_proofs"]==serde_json::to_value(&native.opening_net_proofs).map_err(|e|e.to_string())?)
}
fn reconcile(bundle: &Value) -> CliResult<IfcNativeSource<'_>> {
    if bundle["schema"].as_str() != Some(BUNDLE_SCHEMA) {
        return Err("unsupported IFC import bundle schema".into());
    }
    let text = bundle["source_spf"]
        .as_str()
        .ok_or("IFC bundle needs source SPF text")?;
    let source = prepare_ifc_local_file_source(text).map_err(|e| e.to_string())?;
    if &serde_json::to_value(&source).map_err(|e| e.to_string())? != bundle {
        return Err("IFC bundle source, metadata and native checkpoint do not reconcile".into());
    }
    Ok(source)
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
        products.insert(&r.uuid,json!({"body_id":r.body_id,"name":r.name,"class":r.class,"predefined_type":r.predefined_type,"object_type":r.object_type,
            "storey":spatial.get(&r.storey_id).ok_or("IFC missing storey")?,"containment_uuid":r.containment_uuid,
            "material":material,"quantity":r.quantity,"layer":r.layer.as_ref().map(|l|json!({"name":l.name,"identifier":l.identifier}))}));
    }
    let mut assemblies = std::collections::BTreeMap::new();
    for r in &model.assemblies {
        let mut members = r.member_uuids.clone();
        members.sort_unstable();
        assemblies.insert(&r.uuid, json!({
            "name":r.name,"class":r.class,"predefined_type":r.predefined_type,
            "object_type":r.object_type,"storey":spatial.get(&r.storey_id).ok_or("IFC missing assembly storey")?,
            "world_frame":r.world_frame,"containment_uuid":r.containment_uuid,
            "aggregation_uuid":r.aggregation_uuid,"member_uuids":members,
        }));
    }
    Ok(json!({"project":{"uuid":model.project.uuid,"name":model.project.name},"spatial":spaces,"products":products,"assemblies":assemblies}))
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
        read_ifc4, read_ifc4_planar_exchange, read_ifc_local_file, write_ifc4, write_ifc4_mixed_with_fills, write_ifc4_with_advanced,
        write_ifc4_with_cardinal_facets, write_ifc4_with_openings, Ifc4Error, Ifc4GeometryKind,
        Ifc4OccurrenceProfile, Ifc4Opening, Ifc4ProfileBinding,
    };
    let original_source = reconcile(bundle)?;
    if bundle["source_format"] != "IFC4" {
        return Err(
            "IFC2X3 re-export is not certified; the original SPF is retained in the bundle".into(),
        );
    }
    if !original_source.source_metadata_rows().is_empty() {
        return Err("IFC source-only authored metadata cannot be converted to a new native-emitted file without loss; original SPF is retained in the verified bundle".into());
    }
    let (_, original, planar) = read_ifc_local_file(bundle["source_spf"].as_str().ok_or("missing IFC source")?)
        .map_err(|e| e.to_string())?;
    let mut bodies = original.bodies.iter().collect::<Vec<_>>();
    let body_index: BTreeMap<_, _> = original.bodies.iter().enumerate().map(|(i, b)| (&b.id, i)).collect();
    let mut openings = Vec::new();
    for opening in &original.openings {
        let &host = body_index.get(&opening.host_body_id).ok_or("missing IFC gross host")?;
        bodies[host] = &opening.gross_body;
        openings.push(Ifc4Opening {
            host_body_id: opening.host_body_id.clone(),
            predefined_type: opening.predefined_type,
            uuid: opening.opening_uuid.clone(),
            name: opening.name.clone(),
            relation_uuid: opening.relation_uuid.clone(),
            body: &opening.opening_body,
        });
    }
    let any_analytic=original.geometry_kinds.iter().any(|(_,k)|*k==Ifc4GeometryKind::ExtrudedProfile);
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
    let fills = original
        .openings
        .iter()
        .filter_map(|o| o.filling.clone())
        .collect::<Vec<_>>();
    let (export, profile) = if any_analytic || planar || mixed || !fills.is_empty() {
        // The per-body profile is derived from actually parsed source IFC
        // representation kinds, not the shape's guessed semantic class.
        let profiles = original
            .geometry_kinds
            .iter()
            .map(|(id, k)| Ifc4ProfileBinding {
                body_id: id.clone(),
                profile: match k {
                    Ifc4GeometryKind::AdvancedBrep => Ifc4OccurrenceProfile::AdvancedBrep,
                    Ifc4GeometryKind::ExtrudedProfile => Ifc4OccurrenceProfile::AnalyticSweep,
                    Ifc4GeometryKind::FacetedBrep if planar => Ifc4OccurrenceProfile::PlanarFacets,
                    Ifc4GeometryKind::FacetedBrep => Ifc4OccurrenceProfile::CardinalFacets,
                    Ifc4GeometryKind::ExtrudedCircle
                    | Ifc4GeometryKind::ExtrudedRectangle
                    | Ifc4GeometryKind::Sphere => Ifc4OccurrenceProfile::StrictDefault,
                },
            })
            .collect::<Vec<_>>();
        (
            write_ifc4_mixed_with_fills(&original.model, &bodies, &profiles, &openings, &fills)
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
    let returned = if planar { read_ifc4_planar_exchange(&export.text) } else { read_ifc4(&export.text) }
        .map_err(|e| format!("IFC re-export cold reimport: {e}"))?;
    if semantic_signature(&original.model)? != semantic_signature(&returned.model)?
        || original.bodies.len() != returned.bodies.len()
        || original.openings.len() != returned.openings.len()
        || original.quantities.len() != returned.quantities.len()
    {
        return Err("IFC re-export did not retain complete supported semantic inventory".into());
    }
    let returned_bodies: BTreeMap<_, _> = returned.bodies.iter().map(|b| (&b.id, b)).collect();
    for before in &original.bodies {
        let after = returned_bodies.get(&before.id).ok_or("IFC re-export lost live body")?;
        if body_signature(before)? != body_signature(after)? {
            return Err("IFC re-export exact body signature changed".into());
        }
    }
    let returned_openings: BTreeMap<_, _> = returned.openings.iter().map(|o| (&o.opening_uuid, o)).collect();
    for before in &original.openings {
        let after = returned_openings.get(&before.opening_uuid).ok_or("IFC re-export lost opening")?;
        if before.host_uuid != after.host_uuid
            || before.relation_uuid != after.relation_uuid
            || before.name != after.name
            || before.predefined_type != after.predefined_type
            || before.filling != after.filling
            || before.gross_volume_m3 != after.gross_volume_m3
            || before.removed_volume_m3 != after.removed_volume_m3
            || before.net_volume_m3 != after.net_volume_m3
            || before.combined_host_net_volume_m3 != after.combined_host_net_volume_m3
            || body_signature(&before.gross_body)? != body_signature(&after.gross_body)?
            || body_signature(&before.opening_body)? != body_signature(&after.opening_body)?
        {
            return Err("IFC re-export lost exact gross or void binding".into());
        }
    }
    let returned_quantities: BTreeMap<_, _> = returned.quantities.iter().map(|q| (&q.body_id, q)).collect();
    for before in &original.quantities {
        let after = returned_quantities.get(&before.body_id).ok_or("IFC re-export lost quantity")?;
        let same_quantity=|a:Option<f64>,b:Option<f64>| {
            a==b || (planar && matches!((a,b),(Some(x),Some(y)) if x.is_finite() && y.is_finite()
                && (x-y).abs()<=128.*f64::EPSILON*x.abs().max(y.abs())))
        };
        if !same_quantity(before.native_volume_m3,after.native_volume_m3)
            || !same_quantity(before.native_surface_area_m2,after.native_surface_area_m2)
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
    let Unique(bundle) =
        serde_json::from_str(&text).map_err(|e| format!("invalid IFC import bundle: {e}"))?;
    Ok(bundle)
}

/// Join a detached, unedited native checkpoint back to its original verified
/// IFC semantics. Matching an ID is not enough: native edits can retain the
/// same BodyId. Never infer that an edited checkpoint has these IFC semantics.
fn verify_checkpoint(input: &Path, checkpoint: &Path) -> CliResult<Value> {
    if crate::scene::extension(input) != "json" || crate::scene::extension(checkpoint) != "json" {
        return Err(
            "IFC verification requires a .json import bundle and a .json checkpoint".into(),
        );
    }
    let bundle = read_import_bundle(input)?;
    let extracted = read_limited_utf8(checkpoint, MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES)?;
    if bundle["checkpoint"].as_str() != Some(extracted.as_str()) {
        return Err("IFC checkpoint differs from the original bundle; edited or different checkpoints do not inherit its binding".into());
    }
    let original = reconcile(&bundle)?;
    // The stored field was only the cheap prefilter; source-derived binding is authoritative.
    if !original.matches_checkpoint(extracted.as_bytes()) {
        return Err("IFC checkpoint differs from the certified source binding".into());
    }
    let mut receipt = json!({
        "ok":true, "command":"ifc verify-checkpoint", "schema":BUNDLE_SCHEMA,
        "body_count":bundle["body_count"], "revision":bundle["revision"],
        "source_products":bundle["source_products"], "model":bundle["model"],
        "checkpoint_matches_source_bundle":true, "binding_scope":"original_unedited_checkpoint",
        "editable_ifc_semantics":false, "geometry_only_checkpoint":true,
    });
    if let Some(tolerance) = original.engineering_geometry_tolerance_m() {
        receipt["engineering_geometry_tolerance_m"] = json!(tolerance);
    }
    if !original.source_metadata_rows().is_empty() {
        receipt["source_metadata_row_count"] = json!(original.source_metadata_rows().len());
        receipt["source_metadata_bound_to_original_spf"] = json!(true);
    }
    Ok(receipt)
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    if let [action,input,checkpoint_flag,checkpoint,out_flag,out] = args {
        if action=="factorized-reexport" && checkpoint_flag=="--checkpoint" && out_flag=="--out" {
            let input=Path::new(input);
            let checkpoint=Path::new(checkpoint);
            if crate::scene::extension(input)!="json" || crate::scene::extension(checkpoint)!="json" {
                return Err("factorized IFC re-export requires original import bundle and current native checkpoint".into());
            }
            let output=output_path(out,"ifc")?;
            let bundle=read_import_bundle(input)?;
            if bundle["schema"]!="tomo.ifc-factorized-import/1" || bundle["source_format"]!="IFC4" {
                return Err("expected explicit factorized native import bundle".into());
            }
            let original=bundle["source_spf"].as_str().ok_or("missing original IFC SPF")?;
            let admitted=tomo_cad::ifc4::read_factorized_ifc_document(original).map_err(|e|e.to_string())?;
            if !factorized_matches_bundle(&admitted,&bundle["native"])? {
                return Err("factorized IFC original source and native binding differ".into());
            }
            let current=crate::exact_io::load_selected_checkpoint(checkpoint)?;
            let text=tomo_cad::ifc4::reexport_factorized_ifc_document(&admitted,&current).map_err(|e|e.to_string())?;
            publish_new(output,text.as_bytes())?;
            return Ok(json!({"ok":true,"command":"ifc factorized-reexport","out":output,"native_revision":current.revision(),"logical_product_count":admitted.products.len(),"actual_native_part_count":admitted.products.iter().map(|p|p.parts.len()).sum::<usize>(),"verified_opening_count":admitted.openings.len(),"current_native_geometry_exported":true,"source_product_guids_retained":true,"source_storeys_retained":true,"native_factorized_cold_verified":true,"opening_relationships_reproved":true,"original_spf_replayed_as_output":false}));
        }
    }
    let [action, input, flag, out] = args else {
        return Err("usage: tomo3d ifc import <source.ifc> --out <new-bundle.json>; tomo3d ifc import-factorized <source.ifc> --out <new-bundle.json>; tomo3d ifc factorized-checkpoint <bundle.json> --out <new-checkpoint.json>; tomo3d ifc checkpoint <bundle.json> --out <new-checkpoint.json>; tomo3d ifc verify-checkpoint <bundle.json> --checkpoint <checkpoint.json>; tomo3d ifc re-export <bundle.json> --out <new.ifc>".into());
    };
    if flag
        != (if action == "verify-checkpoint" {
            "--checkpoint"
        } else {
            "--out"
        })
        || input.is_empty()
        || input.starts_with("--")
        || out.is_empty()
        || out.starts_with("--")
    {
        return Err(
            "IFC route requires a valid input and explicit --out or --checkpoint path".into(),
        );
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
            let source = prepare_ifc_local_file_source(text).map_err(|e| e.to_string())?;
            let bytes = publish_bundle(output, &source)?;
            let mut receipt = json!({"ok":true,"command":"ifc import","schema":BUNDLE_SCHEMA,"out":output,
                "body_count":source.source_products().len(),"revision":source.revision(),"source_products":source.source_products(),"bytes":bytes,
                "semantic_metadata_retained":true,"native_checkpoint_embedded":true});
            if let Some(tolerance) = source.engineering_geometry_tolerance_m() {
                receipt["engineering_geometry_tolerance_m"] = json!(tolerance);
            }
            if !source.source_metadata_rows().is_empty() {
                receipt["source_metadata_row_count"] = json!(source.source_metadata_rows().len());
                receipt["source_metadata_bound_to_original_spf"] = json!(true);
            }
            if source.source_format() == tomo_cad::ifc4::IfcSourceSchema::Ifc2x3 {
                receipt["source_format"] = json!(source.source_format());
                receipt["owner_history_retained_in_source_spf"] = json!(true);
            }
            Ok(receipt)
        }
        "import-factorized" => {
            if crate::scene::extension(input)!="ifc" {return Err("factorized IFC import requires an .ifc input".into());}
            let text=read_limited_utf8(input,MAX_SPF_BYTES)?;
            let admitted=tomo_cad::ifc4::read_factorized_ifc_document(&text).map_err(|e|e.to_string())?;
            let _bytes=publish_factorized_bundle(output,&text,&admitted)?;
            Ok(json!({"ok":true,"command":"ifc import-factorized","out":output,"schema":"tomo.ifc-factorized-import/1","logical_product_count":admitted.products.len(),"leaf_body_count":admitted.leaf_body_count,"revision":admitted.revision,"source_product_bindings":admitted.products,"native_checkpoint_embedded":true,"source_metadata_retained":true,"factorized_native_blocks":true,"opening_relationships_supported":"verified_native_net_wall_subset","verified_opening_count":admitted.openings.len(),"verified_filling_count":admitted.openings.iter().filter(|o|o.fill_native_root_id.is_some()).count(),"opening_geometry_retained_in_original_bundle_not_live_material":true}))
        }
        "factorized-checkpoint" => {
            if crate::scene::extension(input)!="json"{return Err("factorized IFC extraction requires a .json import bundle".into());}
            let bundle=read_import_bundle(input)?;
            if bundle["schema"]!="tomo.ifc-factorized-import/1"||bundle["source_format"]!="IFC4"{return Err("expected explicit factorized native import bundle".into());}
            let original=bundle["source_spf"].as_str().ok_or("missing original IFC SPF")?;
            let admitted=tomo_cad::ifc4::read_factorized_ifc_document(original).map_err(|e|e.to_string())?;
            if !factorized_matches_bundle(&admitted,&bundle["native"])?{return Err("factorized IFC original source and actual native checkpoint differ".into());}
            publish_new(output,admitted.checkpoint.as_bytes())?;
            Ok(json!({"ok":true,"command":"ifc factorized-checkpoint","out":output,"revision":admitted.revision,"source_product_bindings":admitted.products,"source_metadata_retained_in_bundle":true,"native_checkpoint_cold_verified":true,"verified_opening_count":admitted.openings.len(),"opening_geometry_retained_in_original_bundle_not_live_material":true}))
        }        "checkpoint" => {
            if crate::scene::extension(input) != "json" {
                return Err("IFC extraction requires a .json import bundle".into());
            }
            let bundle = read_import_bundle(input)?;
            let original = reconcile(&bundle)?;
            publish_new(output, original.checkpoint().as_bytes())?;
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
        _ => Err(
            "unknown IFC action: expected import, import-factorized, checkpoint, factorized-checkpoint, verify-checkpoint or re-export"
                .into(),
        ),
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
