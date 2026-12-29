//! Public DWG transport boundary, not a raw DWG file directory decoder.
//!
//! Autodesk's published drawing-version codes identify exactly the first
//! six bytes. ODA's public section/page overview motivates the separately
//! supplied metadata below. Both sources are cited in the work receipt.
//! This module never opens a protected, masked, or unknown directory. An
//! authorized provider must explicitly supply already-public page metadata
//! and page bytes separately. Version signatures and bounds do not establish
//! authenticity, authorize access, or prove a native container is readable.
use super::{DwgNativeError, DwgVersion, R};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

const MAX_SECTIONS: usize = 128;
pub(super) const MAX_PAGES: usize = 32_768;
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_STORED_BYTES: usize = super::MAX_DWG_SOURCE_BYTES;
pub(super) const MAX_DECODED_BYTES: usize = 192 * 1024 * 1024;

/// Recognize the published six-byte release signature only. Nothing after
/// the signature is inspected, and success does not admit a whole file.
pub fn identify_public_dwg_header(bytes: &[u8]) -> R<DwgVersion> {
    DwgVersion::try_from(
        bytes
            .get(..6)
            .ok_or(DwgNativeError::Malformed("truncated DWG release signature"))?,
    )
}

/// Transport provenance supplied by an authorized producer, not inferred
/// from raw bytes. Unknown access is conservatively treated as unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicSectionAccess {
    Plain,
    Protected,
    Indeterminate,
}

impl PublicSectionAccess {
    fn require_plain(self) -> R<()> {
        match self {
            Self::Plain => Ok(()),
            Self::Protected => Err(DwgNativeError::Unsupported(
                "protected or masked DWG section pages",
            )),
            Self::Indeterminate => Err(DwgNativeError::Unsupported(
                "unverified public DWG section access",
            )),
        }
    }
}

/// Payload codec must be supplied explicitly; a release signature is not
/// a codec selector. Unknown controls are refused before exposing bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicSectionCodec {
    Stored,
    Ac18Lz77,
    Ac21Lz77,
    Other,
}

/// Section identity and its declared logical length. IDs are externally
/// assigned; this verifier does not guess which IDs name Handles or Objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicSectionRow {
    pub id: u32,
    pub decoded_len: u64,
}

/// Stored offsets index only the caller-supplied public page buffer, not
/// the original DWG file or its header. Declared slices exclude padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicPageRow {
    pub id: u32,
    pub section: u32,
    pub stored_offset: u64,
    pub stored_len: u64,
    pub logical_offset: u64,
    pub decoded_len: u64,
    pub access: PublicSectionAccess,
    pub codec: PublicSectionCodec,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPublicPage<'a> {
    id: u32,
    stored: Range<usize>,
    logical: Range<usize>,
    data: &'a [u8],
    codec: PublicSectionCodec,
}

impl<'a> VerifiedPublicPage<'a> {
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn stored_range(&self) -> Range<usize> {
        self.stored.clone()
    }
    pub fn logical_range(&self) -> Range<usize> {
        self.logical.clone()
    }
    pub fn decoded_len(&self) -> usize {
        self.logical.len()
    }
    pub fn bytes(&self) -> &'a [u8] {
        self.data
    }
    pub fn codec(&self) -> PublicSectionCodec {
        self.codec
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPublicSection<'a> {
    id: u32,
    decoded_len: usize,
    pages: Vec<VerifiedPublicPage<'a>>,
}

impl<'a> VerifiedPublicSection<'a> {
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn decoded_len(&self) -> usize {
        self.decoded_len
    }
    /// Strictly contiguous ascending order in section-logical coordinates.
    pub fn pages(&self) -> &[VerifiedPublicPage<'a>] {
        &self.pages
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPublicDwgSections<'a> {
    version: DwgVersion,
    sections: Vec<VerifiedPublicSection<'a>>,
    unclaimed_stored: Vec<Range<usize>>,
}

impl<'a> VerifiedPublicDwgSections<'a> {
    pub fn version(&self) -> DwgVersion {
        self.version
    }
    pub fn sections(&self) -> &[VerifiedPublicSection<'a>] {
        &self.sections
    }
    /// Ranges in the supplied public payload not accounted for by any page.
    /// These may include authorized padding. Their contents are not read or
    /// classified, and these are *not* offsets in an original DWG file.
    pub fn unclaimed_stored_ranges(&self) -> &[Range<usize>] {
        &self.unclaimed_stored
    }

    /// Use when the provider promises a packed sequence of public pages.
    /// Even one unclaimed byte breaks that promise. Complete coverage here
    /// says nothing about whether the provider supplied an entire drawing.
    pub fn require_packed_payload(&self) -> R<()> {
        if self.unclaimed_stored.is_empty() {
            Ok(())
        } else {
            Err(DwgNativeError::Malformed(
                "unclaimed bytes in packed public DWG payload",
            ))
        }
    }

    pub fn section(&self, id: u32) -> Option<&VerifiedPublicSection<'a>> {
        self.sections
            .binary_search_by_key(&id, |s| s.id)
            .ok()
            .map(|i| &self.sections[i])
    }
}

fn limited_len(value: u64, max: usize) -> R<usize> {
    if value == 0 {
        return Err(DwgNativeError::Malformed("zero DWG section/page length"));
    }
    let value = usize::try_from(value).map_err(|_| DwgNativeError::ResourceLimit)?;
    if value > max {
        return Err(DwgNativeError::ResourceLimit);
    }
    Ok(value)
}

fn bounded_range(offset: u64, len: usize, bound: usize) -> R<Range<usize>> {
    let invalid =
        DwgNativeError::Malformed("DWG page range exceeds its declared buffer or section");
    // Check against the app-level buffer in wire-width arithmetic before
    // conversion, so native 64-bit and WASM32 agree on the error class.
    let end = offset
        .checked_add(len as u64)
        .filter(|&end| end <= bound as u64)
        .ok_or(invalid)?;
    Ok(offset as usize..end as usize)
}

fn add_limit(total: usize, additional: usize, limit: usize) -> R<usize> {
    total
        .checked_add(additional)
        .filter(|&n| n <= limit)
        .ok_or(DwgNativeError::ResourceLimit)
}

/// Verify separately supplied metadata for unprotected page data. This is
/// neither a serialized envelope parser nor a decryption/decoding routine.
/// The function only borrows payload slices; it does not inspect stored page
/// contents, decompress data, concatenate sections, or infer world units.
///
/// Admission is all-or-nothing. IDs are unique within their own namespaces,
/// stored pages do not alias, and every declared logical section is exactly
/// covered once. Unclaimed physical gaps and adjacent ranges are allowed.
pub fn verify_public_dwg_sections<'a>(
    version: DwgVersion,
    access: PublicSectionAccess,
    payload: &'a [u8],
    sections: &[PublicSectionRow],
    pages: &[PublicPageRow],
) -> R<VerifiedPublicDwgSections<'a>> {
    access.require_plain()?;
    if payload.len() > MAX_STORED_BYTES || sections.len() > MAX_SECTIONS || pages.len() > MAX_PAGES
    {
        return Err(DwgNativeError::ResourceLimit);
    }
    if sections.is_empty() || pages.is_empty() {
        return Err(DwgNativeError::Malformed("missing DWG sections or pages"));
    }
    // First check every access assertion and codec before touching a range.
    for page in pages {
        page.access.require_plain()?;
    }
    for page in pages {
        if page.codec == PublicSectionCodec::Other {
            return Err(DwgNativeError::Unsupported("unknown public DWG page codec"));
        }
    }
    // Do not accept a raw or version-like container in place of the
    // separately supplied public transport. The first six bytes are used
    // only as a conservative rejection guard, after all access assertions.
    if super::raw_container_signature(payload) {
        return Err(DwgNativeError::WholeFileNotSupported);
    }
    let mut by_id = BTreeMap::new();
    let mut declared_total = 0;
    for s in sections {
        let size = limited_len(s.decoded_len, MAX_DECODED_BYTES)?;
        declared_total = add_limit(declared_total, size, MAX_DECODED_BYTES)?;
        let v = VerifiedPublicSection {
            id: s.id,
            decoded_len: size,
            pages: Vec::new(),
        };
        if by_id.insert(s.id, v).is_some() {
            return Err(DwgNativeError::Malformed("duplicate DWG section id"));
        }
    }
    let mut seen_pages = BTreeSet::new();
    let mut stored_ranges = Vec::with_capacity(pages.len());
    let (mut stored_total, mut decoded_total) = (0, 0);
    for p in pages {
        if !seen_pages.insert(p.id) {
            return Err(DwgNativeError::Malformed("duplicate DWG page id"));
        }
        let section = by_id
            .get_mut(&p.section)
            .ok_or(DwgNativeError::Malformed("orphan DWG page section id"))?;
        let stored_len = limited_len(p.stored_len, MAX_PAGE_BYTES)?;
        let decoded_len = limited_len(p.decoded_len, MAX_PAGE_BYTES)?;
        if p.codec == PublicSectionCodec::Stored && stored_len != decoded_len {
            return Err(DwgNativeError::Malformed("stored DWG page length mismatch"));
        }
        stored_total = add_limit(stored_total, stored_len, MAX_STORED_BYTES)?;
        decoded_total = add_limit(decoded_total, decoded_len, MAX_DECODED_BYTES)?;
        let stored = bounded_range(p.stored_offset, stored_len, payload.len())?;
        let logical = bounded_range(p.logical_offset, decoded_len, section.decoded_len)?;
        stored_ranges.push((stored.start, stored.end));
        section.pages.push(VerifiedPublicPage {
            id: p.id,
            codec: p.codec,
            data: &payload[stored.clone()],
            stored,
            logical,
        });
    }
    stored_ranges.sort_unstable();
    let mut unclaimed_stored = Vec::new();
    let mut next_stored = 0;
    for (start, end) in stored_ranges {
        if start < next_stored {
            return Err(DwgNativeError::Malformed("overlapping stored DWG pages"));
        }
        if next_stored < start {
            unclaimed_stored.push(next_stored..start);
        }
        next_stored = end;
    }
    if next_stored < payload.len() {
        unclaimed_stored.push(next_stored..payload.len());
    }
    if decoded_total != declared_total {
        return Err(DwgNativeError::Malformed(
            "DWG section decoded total mismatch",
        ));
    }
    for s in by_id.values_mut() {
        s.pages.sort_unstable_by_key(|p| (p.logical.start, p.id));
        let mut next = 0;
        for p in &s.pages {
            if p.logical.start != next {
                return Err(DwgNativeError::Malformed(
                    "noncontiguous logical DWG section",
                ));
            }
            next = p.logical.end;
        }
        if next != s.decoded_len {
            return Err(DwgNativeError::Malformed("incomplete logical DWG section"));
        }
    }
    Ok(VerifiedPublicDwgSections {
        version,
        sections: by_id.into_values().collect(),
        unclaimed_stored,
    })
}

#[cfg(test)]
#[path = "section_directory_tests.rs"]
mod tests;
