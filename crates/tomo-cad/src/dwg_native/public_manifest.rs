//! Coherent provenance for a caller-provided public logical section set.
//! This module accepts only the already-verified public transport proof.
//! Source identifiers are externally asserted, not authenticated. Nothing
//! here opens a raw drawing, infers section IDs, recovers protected pages,
//! or implies that an entire drawing was reconstructed.
use super::{
    object_directory::{
        self, CompleteLogicalSelection, DwgUnitsPolicy, LogicalAdmission, LogicalDirectoryError,
        LogicalDirectoryInventory, LogicalObjectDisposition, PlainLogicalDirectoryInput,
    },
    public_metadata::{
        resolve_public_units, PublicMetadataError, PublicUnitEvidence, ResolvedPublicUnits,
    },
    read_public_dwg_section,
    section_directory::{PublicSectionCodec, VerifiedPublicDwgSections, VerifiedPublicSection},
    DwgNativeError, DwgVersion,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PublicLogicalRole {
    Handles,
    Objects,
    /// Explicitly unprocessed provider-owned semantic role. The number is a
    /// nonzero identity, not a native DWG role lookup.
    Other(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicSectionRoleClaim {
    pub source_id: u64,
    pub section_id: u32,
    pub role: PublicLogicalRole,
    pub decoded_len: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicPageOriginClaim {
    pub source_id: u64,
    pub section_id: u32,
    pub page_id: u32,
    pub stored_offset: u64,
    pub stored_len: u64,
    pub logical_offset: u64,
    pub decoded_len: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourcedUnitEvidence {
    pub source_id: u64,
    pub evidence: PublicUnitEvidence,
}
pub struct PublicLogicalManifest<'a> {
    pub source_id: u64,
    pub version: DwgVersion,
    pub roles: &'a [PublicSectionRoleClaim],
    pub pages: &'a [PublicPageOriginClaim],
    /// Independently established document-level field evidence only.
    /// No Header byte extraction is done by this module.
    pub units: &'a [SourcedUnitEvidence],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicManifestError {
    InvalidSourceId,
    SourceMismatch {
        expected: u64,
        actual: u64,
    },
    VersionMismatch,
    ResourceLimit,
    InvalidOtherRole,
    UnknownSection(u32),
    DuplicateSectionClaim(u32),
    DuplicateRole(PublicLogicalRole),
    SectionLengthMismatch(u32),
    UnknownPage(u32),
    DuplicatePageClaim(u32),
    PageSectionMismatch {
        page_id: u32,
        expected: u32,
        actual: u32,
    },
    PageRangeMismatch(u32),
    Metadata(PublicMetadataError),
    Objects(LogicalDirectoryError),
    Section {
        section_id: u32,
        error: DwgNativeError,
    },
    Accounting(&'static str),
    Incomplete(PublicManifestOmissions),
}
type R<T> = Result<T, PublicManifestError>;
const MAX_ROLES: usize = 128;
const MAX_PAGES: usize = super::section_directory::MAX_PAGES;
const MAX_EVIDENCE: usize = 32;
/// Bound expanded provenance independently of the transport and record
/// counts, so fragmented pages cannot multiply unbounded output memory.
const MAX_ORIGIN_SLICES: usize = 131_072;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicPageReceipt {
    pub page_id: u32,
    pub stored_range: Range<usize>,
    pub logical_range: Range<usize>,
    pub codec: PublicSectionCodec,
    /// Whether this exact external transport page was bound by an origin
    /// claim carrying the manifest's source ID.
    pub source_bound: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicSectionReceipt {
    pub section_id: u32,
    pub role: Option<PublicLogicalRole>,
    pub decoded_len: usize,
    /// True only when this logical Handles/Objects role was actually
    /// decoded and its object directory was checked.
    pub processed: bool,
    pub pages: Vec<PublicPageReceipt>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicLogicalPageSlice {
    pub section_id: u32,
    pub page_id: u32,
    /// The logical section interval, not an original file address.
    pub logical_range: Range<usize>,
    /// Relative to the decoded logical page.
    pub page_local_range: Range<usize>,
    /// The full externally stored page slice. With compressed pages this
    /// is NOT a mapping to a per-record stored byte range.
    pub stored_page_range: Range<usize>,
    pub codec: PublicSectionCodec,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicLogicalRangeOrigin {
    pub logical_range: Range<usize>,
    pub pages: Vec<PublicLogicalPageSlice>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicHandleFrameOrigin {
    pub map_page_index: usize,
    pub length: PublicLogicalRangeOrigin,
    pub checksum: PublicLogicalRangeOrigin,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicObjectOrigin {
    pub handle: u64,
    pub object_type: u16,
    pub disposition: LogicalObjectDisposition,
    /// Checked inner Handles-map subpage index, not a transport page ID.
    pub map_page_index: usize,
    pub handle_entry_range: Range<usize>,
    pub object_range: Range<usize>,
    pub handle_pages: Vec<PublicLogicalPageSlice>,
    pub object_pages: Vec<PublicLogicalPageSlice>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicHandleCoverage {
    pub section_bytes: usize,
    pub map_page_count: usize,
    /// Includes every verified page length/CRC, including the terminator.
    pub framing_bytes: usize,
    pub indexed_entry_bytes: usize,
    pub indexed_handles: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PublicManifestOmissions {
    pub missing_required_roles: Vec<PublicLogicalRole>,
    pub unassigned_sections: Vec<u32>,
    pub unprocessed_sections: Vec<u32>,
    pub unbound_pages: Vec<u32>,
    pub unclaimed_stored: Vec<Range<usize>>,
    pub units_missing: bool,
    pub excluded_objects: usize,
    pub unindexed_objects_ranges: usize,
}
impl PublicManifestOmissions {
    pub fn is_empty(&self) -> bool {
        self.missing_required_roles.is_empty()
            && self.unassigned_sections.is_empty()
            && self.unprocessed_sections.is_empty()
            && self.unbound_pages.is_empty()
            && self.unclaimed_stored.is_empty()
            && !self.units_missing
            && self.excluded_objects == 0
            && self.unindexed_objects_ranges == 0
    }
}
#[derive(Debug, PartialEq)]
pub struct PublicLogicalManifestInventory {
    pub source_id: u64,
    pub version: DwgVersion,
    pub sections: Vec<PublicSectionReceipt>,
    pub units: Option<ResolvedPublicUnits>,
    pub handles: Option<PublicHandleCoverage>,
    pub objects: Option<LogicalDirectoryInventory>,
    pub handle_frames: Vec<PublicHandleFrameOrigin>,
    pub objects_preamble: Option<PublicLogicalRangeOrigin>,
    pub unindexed_object_origins: Vec<PublicLogicalRangeOrigin>,
    pub object_origins: Vec<PublicObjectOrigin>,
    pub omissions: PublicManifestOmissions,
}
impl PublicLogicalManifestInventory {
    /// Complete ONLY within the supplied packed public logical role set.
    /// This is never a statement about the completeness of a raw DWG.
    pub fn is_complete(&self) -> bool {
        self.omissions.is_empty()
            && self.objects.as_ref().is_some_and(|x| x.is_complete())
            && self.handles.is_some()
            && self.units.is_some()
    }
}
#[derive(Debug, PartialEq)]
pub struct CompletePublicLogicalManifest {
    pub source_id: u64,
    pub version: DwgVersion,
    pub sections: Vec<PublicSectionReceipt>,
    pub units: ResolvedPublicUnits,
    pub handles: PublicHandleCoverage,
    pub objects: CompleteLogicalSelection,
    pub handle_frames: Vec<PublicHandleFrameOrigin>,
    pub objects_preamble: Option<PublicLogicalRangeOrigin>,
    pub object_origins: Vec<PublicObjectOrigin>,
}

fn source(expected: u64, actual: u64) -> R<()> {
    if expected != actual {
        Err(PublicManifestError::SourceMismatch { expected, actual })
    } else {
        Ok(())
    }
}
fn range_matches(range: Range<usize>, offset: u64, len: u64) -> bool {
    range.start as u64 == offset && range.len() as u64 == len
}
fn span_slices(
    section: &VerifiedPublicSection<'_>,
    span: Range<usize>,
    used: &mut usize,
) -> R<Vec<PublicLogicalPageSlice>> {
    if span.is_empty() || span.end > section.decoded_len() {
        return Err(PublicManifestError::Accounting(
            "record range outside verified logical section",
        ));
    }
    let mut next = span.start;
    let pages = section.pages();
    let first = pages.partition_point(|p| p.logical_range().end <= span.start);
    let mut result = vec![];
    for p in &pages[first..] {
        let pg = p.logical_range();
        if pg.start >= span.end {
            break;
        }
        let lo = pg.start.max(span.start);
        let hi = pg.end.min(span.end);
        if lo != next || hi <= lo {
            return Err(PublicManifestError::Accounting(
                "logical page slices do not exactly cover record",
            ));
        }
        *used = used
            .checked_add(1)
            .filter(|&n| n <= MAX_ORIGIN_SLICES)
            .ok_or(PublicManifestError::ResourceLimit)?;
        result.push(PublicLogicalPageSlice {
            section_id: section.id(),
            page_id: p.id(),
            logical_range: lo..hi,
            page_local_range: lo - pg.start..hi - pg.start,
            stored_page_range: p.stored_range(),
            codec: p.codec(),
        });
        next = hi;
    }
    if next != span.end {
        return Err(PublicManifestError::Accounting(
            "incomplete logical record page origin",
        ));
    }
    Ok(result)
}

/// Inspect only a verified public logical role set. Contradictory metadata
/// is a hard error before reading any section payload. A diagnostic can
/// inventory missing role/page claims and unprocessed sections without
/// representing their contents as imported objects.
pub fn inspect_public_logical_manifest(
    proof: &VerifiedPublicDwgSections<'_>,
    manifest: PublicLogicalManifest<'_>,
    policy: DwgUnitsPolicy,
) -> R<PublicLogicalManifestInventory> {
    if manifest.source_id == 0 {
        return Err(PublicManifestError::InvalidSourceId);
    }
    if manifest.version != proof.version() {
        return Err(PublicManifestError::VersionMismatch);
    }
    if manifest.roles.len() > MAX_ROLES
        || manifest.pages.len() > MAX_PAGES
        || manifest.units.len() > MAX_EVIDENCE
    {
        return Err(PublicManifestError::ResourceLimit);
    }
    let mut role_by_section = BTreeMap::new();
    let mut section_by_role = BTreeMap::new();
    for row in manifest.roles {
        source(manifest.source_id, row.source_id)?;
        if row.role == PublicLogicalRole::Other(0) {
            return Err(PublicManifestError::InvalidOtherRole);
        }
        let s = proof
            .section(row.section_id)
            .ok_or(PublicManifestError::UnknownSection(row.section_id))?;
        if s.decoded_len() as u64 != row.decoded_len {
            return Err(PublicManifestError::SectionLengthMismatch(row.section_id));
        }
        if role_by_section.insert(row.section_id, row.role).is_some() {
            return Err(PublicManifestError::DuplicateSectionClaim(row.section_id));
        }
        if section_by_role.insert(row.role, row.section_id).is_some() {
            return Err(PublicManifestError::DuplicateRole(row.role));
        }
    }
    let mut by_page = BTreeMap::new();
    for s in proof.sections() {
        for p in s.pages() {
            by_page.insert(p.id(), (s.id(), p));
        }
    }
    let mut claimed = BTreeSet::new();
    for row in manifest.pages {
        source(manifest.source_id, row.source_id)?;
        let &(sid, p) = by_page
            .get(&row.page_id)
            .ok_or(PublicManifestError::UnknownPage(row.page_id))?;
        if row.section_id != sid {
            return Err(PublicManifestError::PageSectionMismatch {
                page_id: row.page_id,
                expected: sid,
                actual: row.section_id,
            });
        }
        if !range_matches(p.stored_range(), row.stored_offset, row.stored_len)
            || !range_matches(p.logical_range(), row.logical_offset, row.decoded_len)
        {
            return Err(PublicManifestError::PageRangeMismatch(row.page_id));
        }
        if !claimed.insert(row.page_id) {
            return Err(PublicManifestError::DuplicatePageClaim(row.page_id));
        }
    }
    let mut evidence = vec![];
    for row in manifest.units {
        source(manifest.source_id, row.source_id)?;
        evidence.push(row.evidence);
    }
    let units = match resolve_public_units(LogicalAdmission::VerifiedUnprotected, &evidence, policy)
    {
        Ok(u) => Some(u),
        Err(PublicMetadataError::UnitsRequired) => None,
        Err(e) => return Err(PublicManifestError::Metadata(e)),
    };
    let mut omissions = PublicManifestOmissions {
        unclaimed_stored: proof.unclaimed_stored_ranges().to_vec(),
        units_missing: units.is_none(),
        ..PublicManifestOmissions::default()
    };
    for role in [PublicLogicalRole::Handles, PublicLogicalRole::Objects] {
        if !section_by_role.contains_key(&role) {
            omissions.missing_required_roles.push(role);
        }
    }
    let mut sections = vec![];
    for s in proof.sections() {
        let role = role_by_section.get(&s.id()).copied();
        if role.is_none() {
            omissions.unassigned_sections.push(s.id());
        }
        let pages = s
            .pages()
            .iter()
            .map(|p| {
                let source_bound = claimed.contains(&p.id());
                if !source_bound {
                    omissions.unbound_pages.push(p.id());
                }
                PublicPageReceipt {
                    page_id: p.id(),
                    stored_range: p.stored_range(),
                    logical_range: p.logical_range(),
                    codec: p.codec(),
                    source_bound,
                }
            })
            .collect();
        sections.push(PublicSectionReceipt {
            section_id: s.id(),
            role,
            decoded_len: s.decoded_len(),
            processed: false,
            pages,
        });
    }
    omissions.unbound_pages.sort_unstable();
    let mut objects = None;
    let mut handles = None;
    let mut object_origins = vec![];
    let mut handle_frames = vec![];
    let mut objects_preamble = None;
    let mut unindexed_object_origins = vec![];
    // Required roles must each be explicitly assigned and every constituent
    // page source-bound. Other declared or unassigned sections remain
    // untouched; they cannot silently contribute selected geometry.
    let selected = |role| {
        section_by_role
            .get(&role)
            .and_then(|id| proof.section(*id))
            .filter(|s| s.pages().iter().all(|p| claimed.contains(&p.id())))
    };
    if let (Some(h), Some(o), Some(u)) = (
        selected(PublicLogicalRole::Handles),
        selected(PublicLogicalRole::Objects),
        units.as_ref(),
    ) {
        // The transport proof permits larger generic public sections than
        // the Handles/Objects logical decoder. Refuse an over-limit role
        // from its verified declared decoded length before materializing
        // either payload, compressed or stored.
        object_directory::check_logical_lengths(h.decoded_len(), o.decoded_len())
            .map_err(PublicManifestError::Objects)?;
        let decode = |s: &VerifiedPublicSection<'_>| {
            read_public_dwg_section(s).map_err(|error| PublicManifestError::Section {
                section_id: s.id(),
                error,
            })
        };
        let hbytes = decode(h)?;
        let obytes = decode(o)?;
        let report = object_directory::inspect_plain_logical_directory(
            PlainLogicalDirectoryInput {
                admission: LogicalAdmission::VerifiedUnprotected,
                version: manifest.version,
                handles: &hbytes,
                objects: &obytes,
                source_insunits: u.evidence.first().map(|e| e.insunits),
            },
            policy,
        )
        .map_err(PublicManifestError::Objects)?;
        let map = object_directory::map_rows_with_receipt(&hbytes, obytes.len())
            .map_err(PublicManifestError::Objects)?;
        let entries = report
            .objects
            .iter()
            .map(|e| (e.handle, e))
            .collect::<BTreeMap<_, _>>();
        if entries.len() != map.rows.len() {
            return Err(PublicManifestError::Accounting(
                "Handles rows and indexed object identities differ",
            ));
        }
        let mut used = 0;
        let origin = |section: &VerifiedPublicSection<'_>,
                      span: Range<usize>,
                      used: &mut usize|
         -> R<PublicLogicalRangeOrigin> {
            Ok(PublicLogicalRangeOrigin {
                pages: span_slices(section, span.clone(), used)?,
                logical_range: span,
            })
        };
        for frame in &map.frames {
            handle_frames.push(PublicHandleFrameOrigin {
                map_page_index: frame.map_page_index,
                length: origin(h, frame.length_range.clone(), &mut used)?,
                checksum: origin(h, frame.checksum_range.clone(), &mut used)?,
            });
        }
        if report.coverage.preamble_bytes > 0 {
            objects_preamble = Some(origin(o, 0..report.coverage.preamble_bytes, &mut used)?);
        }
        for span in &report.unindexed {
            unindexed_object_origins.push(origin(o, span.clone(), &mut used)?);
        }
        for row in &map.rows {
            let e = entries
                .get(&row.handle)
                .ok_or(PublicManifestError::Accounting(
                    "missing object provenance for indexed handle",
                ))?;
            if e.byte_range.start != row.object_offset {
                return Err(PublicManifestError::Accounting(
                    "object provenance address differs from verified Handles entry",
                ));
            }
            object_origins.push(PublicObjectOrigin {
                handle: row.handle,
                object_type: e.object_type,
                disposition: e.disposition,
                map_page_index: row.map_page_index,
                handle_entry_range: row.encoded_range.clone(),
                object_range: e.byte_range.clone(),
                handle_pages: span_slices(h, row.encoded_range.clone(), &mut used)?,
                object_pages: span_slices(o, e.byte_range.clone(), &mut used)?,
            });
        }
        // Logical directory order is native Handles map order, not numeric
        // handle sort or transport page order.
        if !object_origins
            .iter()
            .zip(&report.objects)
            .all(|(a, b)| a.handle == b.handle)
        {
            return Err(PublicManifestError::Accounting(
                "object provenance ordering disagrees with indexed directory",
            ));
        }
        for s in &mut sections {
            if s.section_id == h.id() || s.section_id == o.id() {
                s.processed = true;
            }
        }
        omissions.excluded_objects = report.excluded.len();
        omissions.unindexed_objects_ranges = report.unindexed.len();
        handles = Some(PublicHandleCoverage {
            section_bytes: map.section_bytes,
            map_page_count: map.map_page_count,
            framing_bytes: map.framing_bytes,
            indexed_entry_bytes: map.section_bytes - map.framing_bytes,
            indexed_handles: map.rows.len(),
        });
        objects = Some(report);
    }
    omissions.unprocessed_sections = sections
        .iter()
        .filter(|s| !s.processed)
        .map(|s| s.section_id)
        .collect();
    Ok(PublicLogicalManifestInventory {
        source_id: manifest.source_id,
        version: manifest.version,
        sections,
        units,
        handles,
        objects,
        handle_frames,
        objects_preamble,
        unindexed_object_origins,
        object_origins,
        omissions,
    })
}

/// Strict selection is atomic; an incomplete logical manifest never
/// exposes selected geometry as a successful strict read.
pub fn read_public_logical_manifest(
    proof: &VerifiedPublicDwgSections<'_>,
    manifest: PublicLogicalManifest<'_>,
    policy: DwgUnitsPolicy,
) -> R<CompletePublicLogicalManifest> {
    let report = inspect_public_logical_manifest(proof, manifest, policy)?;
    if !report.is_complete() {
        return Err(PublicManifestError::Incomplete(report.omissions));
    }
    let units = report.units.ok_or(PublicManifestError::Accounting(
        "complete manifest lacks units",
    ))?;
    let handles = report.handles.ok_or(PublicManifestError::Accounting(
        "complete manifest lacks Handles coverage",
    ))?;
    let objects = report.objects.ok_or(PublicManifestError::Accounting(
        "complete manifest lacks object inventory",
    ))?;
    Ok(CompletePublicLogicalManifest {
        source_id: report.source_id,
        version: report.version,
        sections: report.sections,
        units,
        handles,
        objects: CompleteLogicalSelection {
            source_insunits: objects.source_insunits,
            objects: objects.objects,
            selected: objects.selected,
            coverage: objects.coverage,
        },
        handle_frames: report.handle_frames,
        objects_preamble: report.objects_preamble,
        object_origins: report.object_origins,
    })
}

#[cfg(test)]
#[path = "public_manifest_tests.rs"]
mod tests;
