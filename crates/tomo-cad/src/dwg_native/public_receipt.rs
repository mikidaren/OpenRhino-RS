//! Stable, machine-readable *receipt* for a supplied verified public logical
//! manifest. No raw DWG command, archive access, source bytes, or geometry
//! payload are exposed here. The provider's attestation is not authentication.
//! All ranges are half-open and refer only to the supplied public transport
//! buffer or its decoded logical sections, never an original file offset.
use super::{
    object_directory::{DwgUnitsPolicy, LogicalDirectoryInventory, LogicalObjectDisposition},
    public_manifest::{
        inspect_public_logical_manifest, read_public_logical_manifest, PublicHandleCoverage,
        PublicHandleFrameOrigin, PublicLogicalManifest, PublicLogicalManifestInventory,
        PublicLogicalPageSlice, PublicLogicalRangeOrigin, PublicLogicalRole, PublicManifestError,
        PublicManifestOmissions, PublicObjectOrigin, PublicSectionReceipt,
    },
    public_metadata::{ResolvedPublicUnits, UnitResolutionOrigin},
    section_directory::{PublicSectionCodec, VerifiedPublicDwgSections},
    DwgUnits, DwgVersion,
};
use serde::Serialize;
use std::ops::Range;

type R<T> = Result<T, PublicManifestError>;
type Span = [usize; 2];
fn span(r: Range<usize>) -> Span {
    [r.start, r.end]
}
fn spans(rs: Vec<Range<usize>>) -> Vec<Span> {
    rs.into_iter().map(span).collect()
}

/// A stable JSON-compatible receipt, not a geometry archive. It is only
/// constructed by the public manifest's actual decoder below. Persistent
/// u64 identities use decimal strings to avoid loss in JSON number clients.
#[derive(Debug, Serialize)]
pub struct PublicLogicalReceipt {
    schema: &'static str,
    scope: &'static str,
    source_attestation: &'static str,
    whole_file_supported: bool,
    contains_geometry_payload: bool,
    mode: &'static str,
    complete_supplied_public_manifest: bool,
    source_id: String,
    version: &'static str,
    sections: Vec<Section>,
    units: Option<Units>,
    handles: Option<HandleCoverage>,
    objects: Option<Objects>,
    handle_frames: Vec<HandleFrame>,
    objects_preamble: Option<RangeOrigin>,
    unindexed_object_origins: Vec<RangeOrigin>,
    object_origins: Vec<ObjectOrigin>,
    omissions: Omissions,
}

fn signature(v: DwgVersion) -> &'static str {
    match v {
        DwgVersion::R2010 => "AC1024",
        DwgVersion::R2013 => "AC1027",
        DwgVersion::R2018 => "AC1032",
    }
}
fn unit(u: DwgUnits) -> &'static str {
    match u {
        DwgUnits::Metres => "metres",
        DwgUnits::Millimetres => "millimetres",
        DwgUnits::Inches => "inches",
        DwgUnits::Feet => "feet",
    }
}
fn codec(c: PublicSectionCodec) -> &'static str {
    match c {
        PublicSectionCodec::Stored => "stored",
        PublicSectionCodec::Ac18Lz77 => "ac18_lz77",
        PublicSectionCodec::Ac21Lz77 => "ac21_lz77",
        PublicSectionCodec::Other => "other",
    }
}
fn disposition(d: LogicalObjectDisposition) -> &'static str {
    match d {
        LogicalObjectDisposition::ExactGeometry => "exact_geometry",
        LogicalObjectDisposition::LayerMetadata => "layer_metadata",
        LogicalObjectDisposition::Excluded => "excluded",
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Role {
    Handles,
    Objects,
    Other { provider_role_id: u32 },
}
impl From<PublicLogicalRole> for Role {
    fn from(r: PublicLogicalRole) -> Self {
        match r {
            PublicLogicalRole::Handles => Self::Handles,
            PublicLogicalRole::Objects => Self::Objects,
            PublicLogicalRole::Other(provider_role_id) => Self::Other { provider_role_id },
        }
    }
}

#[derive(Debug, Serialize)]
struct Page {
    page_id: u32,
    stored_public_range: Span,
    logical_range: Span,
    codec: &'static str,
    source_bound: bool,
}
#[derive(Debug, Serialize)]
struct Section {
    section_id: u32,
    role: Option<Role>,
    decoded_len: usize,
    processed: bool,
    pages: Vec<Page>,
}
impl From<PublicSectionReceipt> for Section {
    fn from(s: PublicSectionReceipt) -> Self {
        Self {
            section_id: s.section_id,
            role: s.role.map(Role::from),
            decoded_len: s.decoded_len,
            processed: s.processed,
            pages: s
                .pages
                .into_iter()
                .map(|p| Page {
                    page_id: p.page_id,
                    stored_public_range: span(p.stored_range),
                    logical_range: span(p.logical_range),
                    codec: codec(p.codec),
                    source_bound: p.source_bound,
                })
                .collect(),
        }
    }
}
#[derive(Debug, Serialize)]
struct UnitEvidence {
    source_field_id: String,
    insunits: u16,
}
#[derive(Debug, Serialize)]
struct Units {
    source_units: &'static str,
    metres_per_unit_numerator: u32,
    metres_per_unit_denominator: u32,
    origin: &'static str,
    evidence: Vec<UnitEvidence>,
}
impl From<ResolvedPublicUnits> for Units {
    fn from(u: ResolvedPublicUnits) -> Self {
        Self {
            source_units: unit(u.units),
            metres_per_unit_numerator: u.metres_per_unit.numerator,
            metres_per_unit_denominator: u.metres_per_unit.denominator,
            origin: match u.origin {
                UnitResolutionOrigin::SourceDeclaration => "source_declaration",
                UnitResolutionOrigin::SourceDeclarationConfirmedByCaller => {
                    "source_declaration_confirmed_by_caller"
                }
                UnitResolutionOrigin::ExplicitForMissingSource => "explicit_for_missing_source",
                UnitResolutionOrigin::ExplicitForUnitlessSource => "explicit_for_unitless_source",
            },
            evidence: u
                .evidence
                .into_iter()
                .map(|e| UnitEvidence {
                    source_field_id: e.source_field_id.to_string(),
                    insunits: e.insunits,
                })
                .collect(),
        }
    }
}
#[derive(Debug, Serialize)]
struct HandleCoverage {
    section_bytes: usize,
    map_page_count: usize,
    framing_bytes: usize,
    indexed_entry_bytes: usize,
    indexed_handles: usize,
}
impl From<PublicHandleCoverage> for HandleCoverage {
    fn from(h: PublicHandleCoverage) -> Self {
        Self {
            section_bytes: h.section_bytes,
            map_page_count: h.map_page_count,
            framing_bytes: h.framing_bytes,
            indexed_entry_bytes: h.indexed_entry_bytes,
            indexed_handles: h.indexed_handles,
        }
    }
}
#[derive(Debug, Serialize)]
struct ObjectCoverage {
    section_bytes: usize,
    preamble_bytes: usize,
    framed_record_bytes: usize,
    unindexed_bytes: usize,
}
#[derive(Debug, Serialize)]
struct Layer {
    handle: String,
    name: String,
    layer_control: String,
    flags: u16,
    color_index: u16,
    color_value: u32,
}
#[derive(Debug, Serialize)]
struct Entity {
    handle: String,
    layer_handle: String,
    analytic_curve_count: usize,
}
#[derive(Debug, Serialize)]
struct Exclusion {
    handle: String,
    object_type: u16,
    logical_objects_range: Span,
    reason: &'static str,
    related_layer_handle: Option<String>,
}
#[derive(Debug, Serialize)]
struct Objects {
    source_insunits: Option<u16>,
    coverage: ObjectCoverage,
    selected_layers: Vec<Layer>,
    selected_entities: Vec<Entity>,
    excluded: Vec<Exclusion>,
    unindexed_logical_ranges: Vec<Span>,
}
impl From<LogicalDirectoryInventory> for Objects {
    fn from(o: LogicalDirectoryInventory) -> Self {
        Self {
            source_insunits: o.source_insunits,
            coverage: ObjectCoverage {
                section_bytes: o.coverage.section_bytes,
                preamble_bytes: o.coverage.preamble_bytes,
                framed_record_bytes: o.coverage.framed_record_bytes,
                unindexed_bytes: o.coverage.unindexed_bytes,
            },
            selected_layers: o
                .selected
                .layers
                .into_values()
                .map(|l| Layer {
                    handle: l.handle.to_string(),
                    name: l.name,
                    layer_control: l.layer_control.to_string(),
                    flags: l.flags,
                    color_index: l.color_index,
                    color_value: l.color_value,
                })
                .collect(),
            selected_entities: o
                .selected
                .entities
                .into_iter()
                .map(|e| Entity {
                    handle: e.source.handle.to_string(),
                    layer_handle: e.source.layer_handle.to_string(),
                    analytic_curve_count: e.curves.len(),
                })
                .collect(),
            excluded: o
                .excluded
                .into_iter()
                .map(|e| Exclusion {
                    handle: e.handle.to_string(),
                    object_type: e.object_type,
                    logical_objects_range: span(e.byte_range),
                    reason: e.reason,
                    related_layer_handle: e.related_layer_handle.map(|h| h.to_string()),
                })
                .collect(),
            unindexed_logical_ranges: spans(o.unindexed),
        }
    }
}
#[derive(Debug, Serialize)]
struct PageSlice {
    section_id: u32,
    page_id: u32,
    logical_range: Span,
    page_local_range: Span,
    /// Full supplied stored page, not a per-record compressed address.
    stored_public_page_range: Span,
    codec: &'static str,
}
impl From<PublicLogicalPageSlice> for PageSlice {
    fn from(p: PublicLogicalPageSlice) -> Self {
        Self {
            section_id: p.section_id,
            page_id: p.page_id,
            logical_range: span(p.logical_range),
            page_local_range: span(p.page_local_range),
            stored_public_page_range: span(p.stored_page_range),
            codec: codec(p.codec),
        }
    }
}
#[derive(Debug, Serialize)]
struct RangeOrigin {
    logical_range: Span,
    pages: Vec<PageSlice>,
}
impl From<PublicLogicalRangeOrigin> for RangeOrigin {
    fn from(r: PublicLogicalRangeOrigin) -> Self {
        Self {
            logical_range: span(r.logical_range),
            pages: r.pages.into_iter().map(PageSlice::from).collect(),
        }
    }
}
#[derive(Debug, Serialize)]
struct HandleFrame {
    map_page_index: usize,
    length: RangeOrigin,
    checksum: RangeOrigin,
}
impl From<PublicHandleFrameOrigin> for HandleFrame {
    fn from(h: PublicHandleFrameOrigin) -> Self {
        Self {
            map_page_index: h.map_page_index,
            length: h.length.into(),
            checksum: h.checksum.into(),
        }
    }
}
#[derive(Debug, Serialize)]
struct ObjectOrigin {
    handle: String,
    object_type: u16,
    disposition: &'static str,
    map_page_index: usize,
    handle_entry_range: Span,
    object_range: Span,
    handle_pages: Vec<PageSlice>,
    object_pages: Vec<PageSlice>,
}
impl From<PublicObjectOrigin> for ObjectOrigin {
    fn from(o: PublicObjectOrigin) -> Self {
        Self {
            handle: o.handle.to_string(),
            object_type: o.object_type,
            disposition: disposition(o.disposition),
            map_page_index: o.map_page_index,
            handle_entry_range: span(o.handle_entry_range),
            object_range: span(o.object_range),
            handle_pages: o.handle_pages.into_iter().map(PageSlice::from).collect(),
            object_pages: o.object_pages.into_iter().map(PageSlice::from).collect(),
        }
    }
}
#[derive(Debug, Serialize)]
struct Omissions {
    missing_required_roles: Vec<Role>,
    unassigned_sections: Vec<u32>,
    unprocessed_sections: Vec<u32>,
    unbound_pages: Vec<u32>,
    unclaimed_public_stored_ranges: Vec<Span>,
    units_missing: bool,
    excluded_objects: usize,
    unindexed_objects_ranges: usize,
}
impl From<PublicManifestOmissions> for Omissions {
    fn from(o: PublicManifestOmissions) -> Self {
        Self {
            missing_required_roles: o
                .missing_required_roles
                .into_iter()
                .map(Role::from)
                .collect(),
            unassigned_sections: o.unassigned_sections,
            unprocessed_sections: o.unprocessed_sections,
            unbound_pages: o.unbound_pages,
            unclaimed_public_stored_ranges: spans(o.unclaimed_stored),
            units_missing: o.units_missing,
            excluded_objects: o.excluded_objects,
            unindexed_objects_ranges: o.unindexed_objects_ranges,
        }
    }
}

fn receipt(r: PublicLogicalManifestInventory, mode: &'static str) -> PublicLogicalReceipt {
    let complete = r.is_complete();
    PublicLogicalReceipt {
        schema: "tomo.dwg.public-logical-receipt/1",
        scope: "supplied_verified_unprotected_public_logical_manifest",
        source_attestation: "caller_asserted_not_authenticated",
        whole_file_supported: false,
        contains_geometry_payload: false,
        mode,
        complete_supplied_public_manifest: complete,
        source_id: r.source_id.to_string(),
        version: signature(r.version),
        sections: r.sections.into_iter().map(Section::from).collect(),
        units: r.units.map(Units::from),
        handles: r.handles.map(HandleCoverage::from),
        objects: r.objects.map(Objects::from),
        handle_frames: r.handle_frames.into_iter().map(HandleFrame::from).collect(),
        objects_preamble: r.objects_preamble.map(RangeOrigin::from),
        unindexed_object_origins: r
            .unindexed_object_origins
            .into_iter()
            .map(RangeOrigin::from)
            .collect(),
        object_origins: r
            .object_origins
            .into_iter()
            .map(ObjectOrigin::from)
            .collect(),
        omissions: r.omissions.into(),
    }
}

/// Diagnostic receipt of the same caller-attested, public logical role set
/// consumed by the public manifest decoder. Missing claims and omissions
/// are explicit; corrupt or contradictory evidence is still an atomic error.
pub fn inspect_public_logical_receipt(
    proof: &VerifiedPublicDwgSections<'_>,
    manifest: PublicLogicalManifest<'_>,
    policy: DwgUnitsPolicy,
) -> R<PublicLogicalReceipt> {
    let inventory = inspect_public_logical_manifest(proof, manifest, policy)?;
    Ok(receipt(inventory, "diagnostic"))
}

/// Strict receipt, only after the actual strict public manifest admission
/// succeeds. A partial selection or any omission yields an error, not a
/// successful receipt. This never reads or certifies an original DWG file.
pub fn read_public_logical_receipt(
    proof: &VerifiedPublicDwgSections<'_>,
    manifest: PublicLogicalManifest<'_>,
    policy: DwgUnitsPolicy,
) -> R<PublicLogicalReceipt> {
    let r = read_public_logical_manifest(proof, manifest, policy)?;
    Ok(receipt(
        PublicLogicalManifestInventory {
            source_id: r.source_id,
            version: r.version,
            sections: r.sections,
            units: Some(r.units),
            handles: Some(r.handles),
            objects: Some(LogicalDirectoryInventory {
                source_insunits: r.objects.source_insunits,
                objects: r.objects.objects,
                selected: r.objects.selected,
                excluded: Vec::new(),
                unindexed: Vec::new(),
                coverage: r.objects.coverage,
            }),
            handle_frames: r.handle_frames,
            objects_preamble: r.objects_preamble,
            unindexed_object_origins: Vec::new(),
            object_origins: r.object_origins,
            omissions: PublicManifestOmissions::default(),
        },
        "strict",
    ))
}
