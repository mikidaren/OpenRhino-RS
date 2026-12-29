//! One authoritative native IFC source and its exact, cold-verified checkpoint.
//! This is pure preparation: no filesystem/IPC, live session, UI or AI authority.
//! An extracted checkpoint is geometry only. Edited checkpoints never acquire
//! the original source binding merely by retaining a product's GlobalId.
use super::{
    ifc_guid, read_ifc4, read_ifc_native_source, read_ifc_local_file, Ifc4Error, Ifc4Import, Ifc4ImportedQuantity,
    Ifc4Model, Ifc4OpeningBinding, IfcSourceSchema, MAX_IFC4_SPF_BYTES,
};
use serde::Serialize;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    session::{KernelSessionErrorV2, KernelSessionV2},
};

pub const IFC_SOURCE_BUNDLE_SCHEMA: &str = "tomo.ifc-import/1";
pub const MAX_IFC_SOURCE_CHECKPOINT_BYTES: usize = 8 * 1024 * 1024;
const MAX_BODIES: usize = 64;
const MAX_INLINE_SPF_BYTES: usize = 32 * 1024 * 1024;
// Matches KernelSessionV2's native atomic import and checkpoint record limits,
// not the number of products that the SPF reader may inspect without editing.
const MAX_LOCAL_FILE_BODIES: usize = 32_768;
/// Explicit selected-file exchange uses native document capacity; inline and
/// web source-bundle admission retain their smaller profile.
// A local native checkpoint contains full B-Rep topology for each product,
// not the much smaller SPF extrusion description. The 12,288-product
// industrial regression exceeds 128 MiB even with compact /7 history.
pub const MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum IfcNativeSourceError {
    #[error(transparent)]
    Decode(#[from] Ifc4Error),
    #[error(transparent)]
    Kernel(#[from] KernelSessionErrorV2),
    #[error("{0}")]
    Certificate(&'static str),
}
impl From<&'static str> for IfcNativeSourceError {
    fn from(message: &'static str) -> Self {
        Self::Certificate(message)
    }
}

type Result<T> = std::result::Result<T, IfcNativeSourceError>;

#[derive(Debug, Serialize)]
pub struct IfcSourceProduct {
    global_id: String,
    body_id: String,
}
impl IfcSourceProduct {
    pub fn global_id(&self) -> &str {
        &self.global_id
    }
    pub fn body_id(&self) -> &str {
        &self.body_id
    }
}

/// Read-only certificate; fields cannot be independently replaced. Own the
/// selected file's UTF-8 `String` or borrow the caller's bounded source.
/// Serialization is the existing `tomo.ifc-import/1` file-bundle contract;
/// hosts should send only a bounded summary, never serialize it as an IPC reply.
#[derive(Serialize)]
pub struct IfcNativeSource<'source> {
    schema: &'static str,
    source_format: IfcSourceSchema,
    source_spf: Cow<'source, str>,
    checkpoint: String,
    revision: u64,
    body_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    engineering_geometry_tolerance_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_precision_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_length_factor_m: Option<f64>,
    model: Ifc4Model,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    source_label_sets: Vec<super::IfcSourceLabelSet>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    source_metadata_rows: Vec<super::IfcSourceMetadataRow>,
    openings: Vec<Ifc4OpeningBinding>,
    quantities: Vec<Ifc4ImportedQuantity>,
    source_products: Vec<IfcSourceProduct>,
    binding: &'static str,
    editable_geometry_requires_explicit_checkpoint_extraction: bool,
}
impl std::fmt::Debug for IfcNativeSource<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IfcNativeSource")
            .field("source_format", &self.source_format)
            .field("source_bytes", &self.source_spf.len())
            .field("checkpoint_bytes", &self.checkpoint.len())
            .field("revision", &self.revision)
            .field("body_count", &self.body_count)
            .finish_non_exhaustive()
    }
}
impl IfcNativeSource<'_> {
    pub fn body_count(&self) -> usize { self.body_count }
    pub fn engineering_geometry_tolerance_m(&self) -> Option<f64> {
        self.engineering_geometry_tolerance_m
    }
    pub fn source_precision_m(&self) -> Option<f64> { self.source_precision_m }
    pub fn source_length_factor_m(&self) -> Option<f64> { self.source_length_factor_m }
    pub fn binding(&self) -> &'static str { self.binding }
    pub fn source_label_sets(&self) -> &[super::IfcSourceLabelSet] { &self.source_label_sets }
    /// Source-bound IFC records retained for review, not editable native geometry.
    pub fn source_metadata_rows(&self) -> &[super::IfcSourceMetadataRow] {
        &self.source_metadata_rows
    }
    pub fn editable_geometry_requires_explicit_checkpoint_extraction(&self) -> bool {
        self.editable_geometry_requires_explicit_checkpoint_extraction
    }
    pub fn source_format(&self) -> IfcSourceSchema {
        self.source_format
    }
    pub fn source_spf(&self) -> &str {
        &self.source_spf
    }
    pub fn checkpoint(&self) -> &str {
        &self.checkpoint
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn model(&self) -> &Ifc4Model {
        &self.model
    }
    pub fn openings(&self) -> &[Ifc4OpeningBinding] {
        &self.openings
    }
    pub fn quantities(&self) -> &[Ifc4ImportedQuantity] {
        &self.quantities
    }
    pub fn source_products(&self) -> &[IfcSourceProduct] {
        &self.source_products
    }
    pub fn matches_checkpoint(&self, checkpoint: &[u8]) -> bool {
        self.checkpoint.as_bytes() == checkpoint
    }
}

fn check_input_len(text: &str, max_bytes: usize) -> Result<()> {
    if text.is_empty() || text.len() > max_bytes {
        return Err("IFC SPF input exceeds byte budget or is empty".into());
    }
    Ok(())
}

/// Preserve the existing IFC4-only transcode and bounded inline contract.
pub fn prepare_ifc4_source<'source>(
    source: impl Into<Cow<'source, str>>,
) -> Result<IfcNativeSource<'source>> {
    let source = source.into();
    check_input_len(&source, MAX_INLINE_SPF_BYTES)?;
    let imported = read_ifc4(&source)?;
    certify_source(
        source,
        IfcSourceSchema::Ifc4,
        imported,
        MAX_BODIES,
        MAX_IFC_SOURCE_CHECKPOINT_BYTES,
    )
}

/// Prepare a selected local file using native IFC4 or the certified IFC2X3
/// subset. Source schema comes from the parsed header and is never relabeled.
pub fn prepare_ifc_file_source<'source>(
    source: impl Into<Cow<'source, str>>,
) -> Result<IfcNativeSource<'source>> {
    let source = source.into();
    check_input_len(&source, MAX_INLINE_SPF_BYTES)?;
    let (schema, imported) = read_ifc_native_source(&source)?;
    certify_source(
        source,
        schema,
        imported,
        MAX_BODIES,
        MAX_IFC_SOURCE_CHECKPOINT_BYTES,
    )
}

/// Native local-file admission for full authored IFC exchange, without expanding
/// bounded inline/MCP or browser transport. Uses existing native body import.
pub fn prepare_ifc_local_file_source<'source>(
    source: impl Into<Cow<'source, str>>,
) -> Result<IfcNativeSource<'source>> {
    let source = source.into();
    check_input_len(&source, MAX_IFC4_SPF_BYTES)?;
    let (schema, imported, _) = read_ifc_local_file(&source)?;
    certify_source(
        source,
        schema,
        imported,
        MAX_LOCAL_FILE_BODIES,
        MAX_IFC_LOCAL_FILE_CHECKPOINT_BYTES,
    )
}

fn certify_source<'source>(
    source: Cow<'source, str>,
    schema: IfcSourceSchema,
    mut imported: Ifc4Import,
    max_bodies: usize,
    max_checkpoint_bytes: usize,
) -> Result<IfcNativeSource<'source>> {
    let namespace = schema.identity_namespace();
    let engineering_geometry_tolerance_m = imported.local_engineering.then_some(1e-9);
    let volume_agrees = |actual: f64, expected: f64| {
        if let Some(tol) = engineering_geometry_tolerance_m {
            actual.is_finite() && expected.is_finite()
                && (actual - expected).abs() <= tol * expected.abs().max(1.0)
        } else {
            actual == expected
        }
    };
    if imported.bodies.is_empty() || imported.bodies.len() > max_bodies {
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
    let mut requested_quantities = BTreeMap::new();
    for occurrence in &imported.model.occurrences {
        let id = &occurrence.body_id.0;
        let guid = ifc_guid(&occurrence.uuid)?;
        if *id != format!("{namespace}:{guid}")
            || !ids.contains(id)
            || !mapped.insert(id.clone())
            || !guids.insert(guid.clone())
        {
            return Err(
                "IFC imported semantic occurrence and body identity do not reconcile".into(),
            );
        }
        products.push(IfcSourceProduct {
            global_id: guid,
            body_id: id.clone(),
        });
        if let Some(q) = &occurrence.quantity {
            requested_quantities.insert(id.clone(), (q.volume, q.surface_area));
        }
    }
    products.sort_by(|a, b| a.global_id.cmp(&b.global_id));
    if mapped != ids {
        return Err("IFC imported bodies and semantic occurrence inventory differ".into());
    }
    // Opening cutter IDs are provenance only, not live material products.
    // The importer must already have cut and certified the host geometry.
    let mut opening_hosts = BTreeMap::<String, Vec<&Ifc4OpeningBinding>>::new();
    for opening in &imported.openings {
        let opening_guid = ifc_guid(&opening.opening_uuid)?;
        let host_guid = ifc_guid(&opening.host_uuid)?;
        let relation_guid = ifc_guid(&opening.relation_uuid)?;
        if opening.host_body_id.0 != format!("{namespace}:{host_guid}")
            || opening.opening_body_id.0 != format!("{namespace}:{opening_guid}")
            || opening.gross_body.id != opening.host_body_id
            || opening.opening_body.id != opening.opening_body_id
            || !ids.contains(&opening.host_body_id.0)
            || ids.contains(&opening.opening_body_id.0)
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
            || !volume_agrees(opening.gross_volume_m3 - opening.removed_volume_m3, opening.net_volume_m3)
        {
            return Err("IFC opening provenance does not reconcile with the cut host".into());
        }
        if let Some(fill) = &opening.filling {
            if !ids.contains(&fill.filling_body_id.0)
                || !guids.insert(ifc_guid(&fill.relation_uuid)?)
            {
                return Err("IFC filling source identity does not reconcile".into());
            }
        }
        opening_hosts
            .entry(opening.host_body_id.0.clone())
            .or_default()
            .push(opening);
    }
    let by_id = if opening_hosts.is_empty() {
        BTreeMap::new()
    } else {
        imported.bodies.iter().map(|b| (b.id.0.as_str(), b)).collect()
    };
    for (id, rows) in opening_hosts {
        let first = rows[0];
        let net = first
            .combined_host_net_volume_m3
            .unwrap_or(first.net_volume_m3);
        let mut local = (*by_id.get(id.as_str()).ok_or("missing IFC net host")?).clone();
        local.placement = tomo_nurbs::brep::v2::RigidPlacement::try_from(tomo_geom::Plane::xy())
            .map_err(|_| "invalid host placement")?;
        let actual = tomo_nurbs::brep::v2::measure::measure(&local)
            .map_err(|_| "missing IFC net host volume")?
            .volume;
        if !volume_agrees(actual, net)
            || rows.iter().any(|r| {
                r.gross_body != first.gross_body
                    || r.combined_host_net_volume_m3 != first.combined_host_net_volume_m3
            })
            || (rows.len() > 1) != first.combined_host_net_volume_m3.is_some()
        {
            return Err("IFC combined opening host evidence does not reconcile".into());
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
                "exact_binary64" | "canonical_15_significant_decimal" | "engineering_binary64_roundoff"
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
    let mut session = KernelSessionV2::new("cli-native-ifc-import")?;
    session.import_bodies_atomic_at(0, imported.bodies)?;
    let checkpoint = write_bounded_checkpoint(&session, max_checkpoint_bytes)?;
    let cold = KernelSessionV2::import_checkpoint_json("cli-ifc-cold", &checkpoint)?;
    if cold.revision() != session.revision()
        || cold.history_depths() != session.history_depths()
        || !cold.entities().eq(session.entities())
        || cold.document_graph() != session.document_graph()
    {
        return Err("IFC native checkpoint failed exact cold roundtrip".into());
    }
    drop(session);
    if !checkpoint_bytes_match(&cold, checkpoint.as_bytes())? {
        return Err("IFC native checkpoint failed exact cold roundtrip".into());
    }
    for id in &ids {
        cold.body(&EntityIdV2(id.clone()))?;
    }
    imported
        .quantities
        .sort_by(|a, b| a.body_id.cmp(&b.body_id));
    imported
        .openings
        .sort_by(|a, b| a.opening_uuid.cmp(&b.opening_uuid));
    Ok(IfcNativeSource {
        schema: IFC_SOURCE_BUNDLE_SCHEMA,
        source_format: schema,
        source_spf: source,
        checkpoint,
        revision: cold.revision(),
        body_count: ids.len(),
        engineering_geometry_tolerance_m,
        source_precision_m: imported.source_precision_m,
        source_length_factor_m: imported.source_length_factor_m,
        model: imported.model,
        source_label_sets: imported.source_label_sets,
        source_metadata_rows: imported.source_metadata_rows,
        openings: imported.openings,
        quantities: imported.quantities,
        source_products: products,
        binding: "cold_reparse_complete_source_and_checkpoint",
        editable_geometry_requires_explicit_checkpoint_extraction: true,
    })
}

/// Cap growth while serializing rather than after allocating an arbitrarily
/// large checkpoint. Rust's growable buffer may otherwise double at its cap.
fn write_bounded_checkpoint(session: &KernelSessionV2, limit: usize) -> Result<String> {
    struct Bounded {
        bytes: Vec<u8>,
        limit: usize,
        exceeded: bool,
    }
    impl Write for Bounded {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let Some(end) = self.bytes.len().checked_add(data.len()).filter(|&n| n <= self.limit)
            else {
                self.exceeded = true;
                return Err(io::ErrorKind::FileTooLarge.into());
            };
            if end > self.bytes.capacity() {
                let capacity = self.bytes.capacity().saturating_mul(2).min(self.limit).max(end);
                self.bytes.try_reserve_exact(capacity - self.bytes.len())
                    .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
            }
            self.bytes.extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut out = Bounded { bytes: Vec::new(), limit, exceeded: false };
    let result = session.write_checkpoint_json(&mut out);
    if out.exceeded {
        return Err("IFC native checkpoint exceeds byte budget".into());
    }
    result?;
    String::from_utf8(out.bytes).map_err(|_| "IFC native checkpoint is not UTF-8".into())
}

/// Preserve byte-exact cold verification without constructing a second large
/// checkpoint String. Non-comparison I/O/encoding errors still propagate.
fn checkpoint_bytes_match(session: &KernelSessionV2, expected: &[u8]) -> Result<bool> {
    struct Compare<'a> {
        remaining: &'a [u8],
        mismatch: bool,
    }
    impl Write for Compare<'_> {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            match self.remaining.strip_prefix(data) {
                Some(rest) => {
                    self.remaining = rest;
                    Ok(data.len())
                }
                None => {
                    self.mismatch = true;
                    Err(io::ErrorKind::InvalidData.into())
                }
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut out = Compare { remaining: expected, mismatch: false };
    let result = session.write_checkpoint_json(&mut out);
    if out.mismatch {
        return Ok(false);
    }
    result?;
    Ok(out.remaining.is_empty())
}
