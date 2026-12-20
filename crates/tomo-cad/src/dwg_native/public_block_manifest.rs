//! Scoped reconciliation tied to the same already-admitted public logical
//! Handles/Objects bytes. No independent caller-supplied block record bytes
//! enter this bridge. Provider identity/metadata claims are not authenticated;
//! record spans, source roles and object identities are structurally bound.
//! This is neither a raw DWG reader nor a complete logical drawing import.
use super::{
    object_directory::{DwgUnitsPolicy, LogicalAdmission},
    public_blocks::header_evidence::{
        inspect_supplied_block_metadata, SourcedPlainBlockRecord, SuppliedBlockHeader,
        SuppliedBlockMetadataInventory,
    },
    public_manifest::{
        inspect_public_logical_manifest, PublicLogicalManifest, PublicLogicalManifestInventory,
        PublicLogicalRole, PublicManifestError, PublicManifestOmissions,
    },
    read_public_dwg_section,
    section_directory::VerifiedPublicDwgSections,
    DwgNativeError, PlainDwgRecord,
};
use std::collections::{BTreeMap, BTreeSet};

const MAX_SCOPE: usize = 32_768;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestBlockError {
    InvalidScope,
    DuplicateScopeHandle(u64),
    UnknownScopeHandle(u64),
    Manifest(PublicManifestError),
    /// No admitted Handles/Objects directory; the omissions report explains
    /// which required logical inputs were unavailable. No scope was decoded.
    DirectoryUnavailable(PublicManifestOmissions),
    Accounting(&'static str),
    Section(DwgNativeError),
    Blocks(DwgNativeError),
}

#[derive(Debug, PartialEq)]
pub struct ManifestBoundBlockMetadata {
    /// Full original public logical diagnostic, including exclusions and
    /// unindexed/unprocessed/unclaimed ranges. Never silently promoted to
    /// a complete drawing by successful scoped block reconciliation.
    pub manifest: PublicLogicalManifestInventory,
    /// Independent explicit caller selection, canonical handle order.
    pub selected_handles: Vec<u64>,
    /// Every indexed object handle outside that selection, including excluded
    /// native objects. Unindexed bytes are in the manifest omissions/origins.
    pub unselected_handles: Vec<u64>,
    /// Exactly the selected record identities re-read from that manifest's
    /// verified Objects bytes. Header fields and non-INSERT member owner
    /// payloads are still independently supplied, not decoded here.
    pub blocks: SuppliedBlockMetadataInventory,
}

impl ManifestBoundBlockMetadata {
    pub fn is_scoped_reference_subgraph_reconciled(&self) -> bool {
        self.blocks.is_supplied_reference_subgraph_reconciled()
    }
}

/// Read a bounded explicit block-related scope from the exact same verified
/// public logical object directory. Both required roles must have been
/// processed with source-bound pages and valid Handles map/record framing.
/// A reconciled *scoped* reference graph says nothing about unselected
/// objects, manifest exclusions or whole-file coverage; the caller receives
/// those omissions in all successful diagnostic receipts.
pub fn inspect_manifest_bound_block_metadata(
    proof: &VerifiedPublicDwgSections<'_>,
    manifest: PublicLogicalManifest<'_>,
    units_policy: DwgUnitsPolicy,
    scope: &[u64],
    headers: &[SuppliedBlockHeader],
) -> Result<ManifestBoundBlockMetadata, ManifestBlockError> {
    use ManifestBlockError as E;
    if scope.is_empty() || scope.len() > MAX_SCOPE || scope.contains(&0) {
        return Err(E::InvalidScope);
    }
    let mut selected = BTreeSet::new();
    for &handle in scope {
        if !selected.insert(handle) {
            return Err(E::DuplicateScopeHandle(handle));
        }
    }

    // No public receipt or independent record bytes are accepted from the
    // caller here: create the directory/provenance from the actual proof.
    let report =
        inspect_public_logical_manifest(proof, manifest, units_policy).map_err(E::Manifest)?;
    let directory = report
        .objects
        .as_ref()
        .ok_or_else(|| E::DirectoryUnavailable(report.omissions.clone()))?;
    // The inspector's processed flag is only set after both required roles
    // and every constituent page have been source-bound and decoded.
    for role in [PublicLogicalRole::Handles, PublicLogicalRole::Objects] {
        let mut admitted = report.sections.iter().filter(|s| {
            s.role == Some(role) && s.processed && s.pages.iter().all(|p| p.source_bound)
        });
        if admitted.next().is_none() || admitted.next().is_some() {
            return Err(E::DirectoryUnavailable(report.omissions.clone()));
        }
    }
    let object_role = report
        .sections
        .iter()
        .find(|s| s.role == Some(PublicLogicalRole::Objects) && s.processed)
        .ok_or(E::Accounting("missing processed Objects role"))?;
    let admitted_objects = proof.section(object_role.section_id).ok_or(E::Accounting(
        "processed Objects section missing from proof",
    ))?;

    let origins: BTreeMap<_, _> = report
        .object_origins
        .iter()
        .map(|o| (o.handle, o))
        .collect();
    let indexed: BTreeMap<_, _> = directory.objects.iter().map(|e| (e.handle, e)).collect();
    if origins.len() != directory.objects.len()
        || indexed.len() != directory.objects.len()
        || report.object_origins.len() != directory.objects.len()
    {
        return Err(E::Accounting(
            "inconsistent indexed object origin identities",
        ));
    }
    for &handle in &selected {
        if !indexed.contains_key(&handle) {
            return Err(E::UnknownScopeHandle(handle));
        }
    }
    let unselected_handles = indexed
        .keys()
        .filter(|h| !selected.contains(h))
        .copied()
        .collect();

    // Re-read the same verified public object pages, not a new caller file
    // or byte slice. The directory has already verified record framing, CRC
    // and non-overlap. The block inspector also checks each scoped record's
    // actual handle/type and dependencies again.
    let object_bytes = read_public_dwg_section(admitted_objects).map_err(E::Section)?;
    if object_bytes.len() != directory.coverage.section_bytes {
        return Err(E::Accounting(
            "logical Objects length disagrees with receipt",
        ));
    }
    let mut records = Vec::with_capacity(selected.len());
    let mut expected = BTreeMap::new();
    for &handle in &selected {
        let entry = indexed[&handle];
        let origin = origins
            .get(&handle)
            .ok_or(E::Accounting("indexed scope handle has no provenance"))?;
        if entry.byte_range != origin.object_range
            || entry.object_type != origin.object_type
            || entry.disposition != origin.disposition
            || origin.object_pages.is_empty()
            || origin
                .object_pages
                .iter()
                .any(|p| p.section_id != object_role.section_id)
        {
            return Err(E::Accounting(
                "scope record origin disagrees with verified directory",
            ));
        }
        let bytes = object_bytes
            .get(origin.object_range.clone())
            .filter(|r| !r.is_empty())
            .ok_or(E::Accounting("scope record outside verified Objects bytes"))?;
        records.push(SourcedPlainBlockRecord {
            source_id: report.source_id,
            record: PlainDwgRecord { handle, bytes },
        });
        expected.insert(handle, entry.object_type);
    }

    let blocks = inspect_supplied_block_metadata(
        LogicalAdmission::VerifiedUnprotected,
        report.version,
        report.source_id,
        headers,
        &records,
    )
    .map_err(E::Blocks)?;
    let actual: BTreeMap<_, _> = blocks
        .receipts
        .iter()
        .map(|r| (r.handle, r.object_type))
        .collect();
    if blocks.source_id != report.source_id
        || blocks.version != report.version
        || blocks.receipts.len() != expected.len()
        || actual != expected
    {
        return Err(E::Accounting(
            "scoped block receipts do not reconcile indexed identities",
        ));
    }

    Ok(ManifestBoundBlockMetadata {
        manifest: report,
        selected_handles: selected.into_iter().collect(),
        unselected_handles,
        blocks,
    })
}

#[cfg(test)]
#[path = "public_block_manifest_tests.rs"]
mod tests;
