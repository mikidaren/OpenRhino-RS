//! Binding of independently supplied static BLOCK_HEADER metadata to already
//! clear, CRC-framed native object identities. This does not decode the
//! BLOCK_HEADER payload or establish authenticity of caller-supplied fields.
//! Geometry and non-INSERT owner payloads remain undecoded. No whole-container
//! reading, page discovery, external references, or occurrence expansion.
use super::super::{layer, object_record};
use super::{
    read_insert, read_public_block_references, Bad, DwgNativeError, DwgVersion, LogicalAdmission,
    PlainDwgRecord, PublicBlockReferenceGraph, StaticBlockDefinition, StaticInsert, Uns, LIMIT,
};
use std::collections::{BTreeMap, BTreeSet};
type R<T> = Result<T, DwgNativeError>;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const UNASSIGNED: &str = "record has no admitted supplied block role";

/// Caller-provided source classification; verified here only for eligibility,
/// not authenticated by a BLOCK_HEADER payload decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuppliedBlockProfile {
    StaticLocal,
    ExternalOrDependent,
    AnonymousOrLayout,
    DynamicOrAttributed,
    Unknown,
}

/// Metadata from an independently admitted source. Its original ordering,
/// local units and named coordinates are retained, never used as drawing units.
#[derive(Debug, Clone, PartialEq)]
pub struct SuppliedBlockHeader {
    pub source_id: u64,
    pub field_evidence_id: u64,
    pub profile: SuppliedBlockProfile,
    pub definition: StaticBlockDefinition,
    pub block_control: u64,
    pub block_begin: u64,
    pub block_end: u64,
    pub ordered_members: Vec<u64>,
    pub insert_backlinks: Vec<u64>,
    pub block_local_units: Option<u16>,
}

/// Records must carry the same caller-established source identity as the
/// supplied metadata. Matching identities alone are not access authorization.
pub struct SourcedPlainBlockRecord<'a> {
    pub source_id: u64,
    pub record: PlainDwgRecord<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockRecordRole {
    /// Record framing, type, CRC and object handle only, not field payload.
    SuppliedHeaderIdentity,
    ControlIdentityOnly,
    BoundaryIdentityOnly,
    /// Native LAYER payload validated; only its identity retained here.
    ValidatedLayerIdentity,
    /// Membership is supplied metadata; member payload/actual owner not decoded.
    SuppliedMemberIdentityOnly,
    DecodedStaticInsert,
    Excluded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockRecordReceipt {
    pub handle: u64,
    pub object_type: u16,
    pub role: BlockRecordRole,
    pub exclusion: Option<&'static str>,
}

/// Every supplied record has one identity receipt. A resolved subgraph proves
/// relationships of decoded INSERTs against supplied metadata and identity
/// receipts only. It is not a decoded BLOCK_HEADER body, block geometry,
/// logical drawing completeness, or whole-file coverage assertion.
#[derive(Debug, PartialEq)]
pub struct SuppliedBlockMetadataInventory {
    pub source_id: u64,
    pub version: DwgVersion,
    pub supplied_headers: BTreeMap<u64, SuppliedBlockHeader>,
    pub receipts: Vec<BlockRecordReceipt>,
    /// Present only when every supplied scoped record was eligible and all
    /// static INSERT dependencies and backlinks reconcile. No partial graph.
    pub reference_graph: Option<PublicBlockReferenceGraph>,
}

impl SuppliedBlockMetadataInventory {
    pub fn is_supplied_reference_subgraph_reconciled(&self) -> bool {
        self.reference_graph.is_some()
            && self
                .receipts
                .iter()
                .all(|r| r.role != BlockRecordRole::Excluded)
    }
}

fn charge(total: &mut usize, count: usize, limit: usize) -> R<()> {
    *total = total
        .checked_add(count)
        .ok_or(DwgNativeError::ResourceLimit)?;
    if *total > limit {
        return Err(DwgNativeError::ResourceLimit);
    }
    Ok(())
}

fn excluded(receipt: &mut BlockRecordReceipt, reason: &'static str) {
    receipt.role = BlockRecordRole::Excluded;
    receipt.exclusion = Some(reason);
}

fn assign(
    receipts: &mut BTreeMap<u64, BlockRecordReceipt>,
    handle: u64,
    expected: u16,
    role: BlockRecordRole,
    share: bool,
) -> R<()> {
    let r = receipts
        .get_mut(&handle)
        .ok_or(Bad("missing declared block record"))?;
    if r.object_type != expected {
        return Err(Bad("declared block reference has wrong native object type"));
    }
    // Only the shared BLOCK_CONTROL identity can occupy the same role more
    // than once. Individual block boundaries, definitions and membership are
    // independently exclusive; each occurrence is its own record.
    if !(r.role == BlockRecordRole::Excluded && r.exclusion == Some(UNASSIGNED))
        && !(share && r.role == role)
    {
        return Err(Bad("conflicting block record roles"));
    }
    r.role = role;
    r.exclusion = None;
    Ok(())
}

/// Diagnostic receipt for a separately admitted block-related record slice.
/// Malformed framing, checksum, source identity, type or role discrepancies
/// are atomic errors. Unsupported profile/records are explicit exclusions;
/// they prevent publication of a resolved static reference graph.
pub fn inspect_supplied_block_metadata(
    admission: LogicalAdmission,
    version: DwgVersion,
    source_id: u64,
    headers: &[SuppliedBlockHeader],
    records: &[SourcedPlainBlockRecord<'_>],
) -> R<SuppliedBlockMetadataInventory> {
    if admission != LogicalAdmission::VerifiedUnprotected {
        return Err(Uns(
            "supplied block reconciliation requires verified unprotected records",
        ));
    }
    if source_id == 0 {
        return Err(Bad("null block source identity"));
    }
    let mut budget = 0;
    charge(&mut budget, records.len(), LIMIT)?;
    charge(&mut budget, headers.len(), LIMIT)?;
    let mut bytes = 0;
    // An explicit one-to-one native record receipt, not a guessed definition
    // list or unchecked metadata handle. Unknown object payloads are not read.
    let mut recs = BTreeMap::new();
    let mut receipts = BTreeMap::new();
    for source in records {
        if source.source_id != source_id {
            return Err(Bad("foreign block record source identity"));
        }
        let rec = &source.record;
        if rec
            .bytes
            .get(..6)
            .is_some_and(|s| &s[..2] == b"AC" && s[2..].iter().all(u8::is_ascii_digit))
        {
            return Err(DwgNativeError::WholeFileNotSupported);
        }
        charge(&mut bytes, rec.bytes.len(), MAX_BYTES)?;
        if rec.handle == 0 || recs.insert(rec.handle, rec).is_some() {
            return Err(Bad("duplicate or null block record identity"));
        }
        let (end, mut bits, _) = object_record(rec.bytes, 0)?;
        if end != rec.bytes.len() {
            return Err(Bad("trailing bytes in block record"));
        }
        let object_type = bits.ot()?;
        if bits.handle()? != (0, rec.handle) {
            return Err(Bad("block record object identity mismatch"));
        }
        receipts.insert(
            rec.handle,
            BlockRecordReceipt {
                handle: rec.handle,
                object_type,
                role: BlockRecordRole::Excluded,
                exclusion: Some(UNASSIGNED),
            },
        );
    }
    let mut by_id = BTreeMap::new();
    let mut evidence_ids = BTreeSet::new();
    let mut members = BTreeMap::new();
    let mut backlinks = BTreeMap::new();
    let mut static_definitions = Vec::new();
    let mut control = None;
    let mut names = BTreeSet::new();
    for h in headers {
        if h.source_id != source_id
            || h.field_evidence_id == 0
            || !evidence_ids.insert(h.field_evidence_id)
        {
            return Err(Bad("foreign or duplicate supplied block evidence"));
        }
        let d = &h.definition;
        if d.handle == 0
            || d.name.is_empty()
            || d.name.len() > 1024
            || d.name.chars().any(char::is_control)
            || !d.base_point.iter().all(|v| v.is_finite())
        {
            return Err(Bad("invalid supplied header metadata"));
        }
        charge(&mut bytes, d.name.len(), MAX_BYTES)?;
        charge(&mut budget, h.ordered_members.len(), LIMIT)?;
        charge(&mut budget, h.insert_backlinks.len(), LIMIT)?;
        if by_id.insert(d.handle, h.clone()).is_some() {
            return Err(Bad("duplicate supplied block header"));
        }
        assign(
            &mut receipts,
            d.handle,
            49,
            BlockRecordRole::SuppliedHeaderIdentity,
            false,
        )?;
        if h.profile != SuppliedBlockProfile::StaticLocal || d.name.starts_with('*') {
            excluded(
                receipts
                    .get_mut(&d.handle)
                    .ok_or(Bad("missing supplied header receipt"))?,
                "supplied block is not an admitted static local named definition",
            );
            continue;
        }
        // One named local block table; lookups remain native handles, not names.
        if control.is_some_and(|id| id != h.block_control)
            || !names.insert(d.name.to_ascii_lowercase())
        {
            return Err(Bad("ambiguous supplied local block table or name"));
        }
        control = Some(h.block_control);
        assign(
            &mut receipts,
            h.block_control,
            48,
            BlockRecordRole::ControlIdentityOnly,
            true,
        )?;
        assign(
            &mut receipts,
            h.block_begin,
            4,
            BlockRecordRole::BoundaryIdentityOnly,
            false,
        )?;
        assign(
            &mut receipts,
            h.block_end,
            5,
            BlockRecordRole::BoundaryIdentityOnly,
            false,
        )?;
        for &member in &h.ordered_members {
            if members.insert(member, d.handle).is_some() || member == d.handle {
                return Err(Bad("ambiguous or self-owned supplied block member"));
            }
            let r = receipts
                .get_mut(&member)
                .ok_or(Bad("missing supplied block member record"))?;
            // Only the native kinds already understood by the ordinary exact
            // curve selection plus static INSERT are eligible identities.
            // Their explicit owner/geometry remains undecoded by this API.
            if !matches!(r.object_type, 7 | 17 | 18 | 19 | 0x24 | 0x4d) {
                if matches!(r.object_type, 4 | 5 | 48 | 49 | 51) {
                    return Err(Bad("nonmember metadata record used as block member"));
                }
                excluded(r, "unsupported supplied block member record type");
                continue;
            }
            if r.object_type != 7 {
                let t = r.object_type;
                assign(
                    &mut receipts,
                    member,
                    t,
                    BlockRecordRole::SuppliedMemberIdentityOnly,
                    false,
                )?;
            }
        }
        for &insert in &h.insert_backlinks {
            if backlinks.insert(insert, d.handle).is_some() {
                return Err(Bad("duplicate supplied INSERT backlink"));
            }
            let r = receipts
                .get(&insert)
                .ok_or(Bad("missing supplied INSERT backlink record"))?;
            if r.object_type != 7 {
                return Err(Bad("supplied INSERT backlink has wrong object type"));
            }
        }
        static_definitions.push(d.clone());
    }
    // Decode actual static INSERTs and layer semantics separately. An
    // unsupported record remains visible, never promoted to metadata success.
    let mut actual = BTreeMap::<u64, StaticInsert>::new();
    let mut layer_ids = Vec::new();
    let mut insert_recs = Vec::new();
    for (&handle, rec) in &recs {
        match receipts[&handle].object_type {
            7 => match read_insert(version, rec) {
                Ok(i) => {
                    assign(
                        &mut receipts,
                        handle,
                        7,
                        BlockRecordRole::DecodedStaticInsert,
                        false,
                    )?;
                    actual.insert(handle, i);
                    insert_recs.push(PlainDwgRecord {
                        handle,
                        bytes: rec.bytes,
                    });
                }
                Err(Uns(reason)) => excluded(
                    receipts
                        .get_mut(&handle)
                        .ok_or(Bad("missing validated record receipt"))?,
                    reason,
                ),
                Err(e) => return Err(e),
            },
            51 => {
                // Apply the existing bounded LAYER validator, but retain only
                // role/handle here; this is not expanded drawing metadata.
                let (_, mut bits, total) = object_record(rec.bytes, 0)?;
                bits.ot()?;
                match layer(version, handle, &mut bits, total) {
                    Ok(_) => {
                        assign(
                            &mut receipts,
                            handle,
                            51,
                            BlockRecordRole::ValidatedLayerIdentity,
                            false,
                        )?;
                        layer_ids.push(handle);
                    }
                    Err(Uns(reason)) => excluded(
                        receipts
                            .get_mut(&handle)
                            .ok_or(Bad("missing validated record receipt"))?,
                        reason,
                    ),
                    Err(e) => return Err(e),
                }
            }
            _ => {}
        }
    }
    // Check every decoded INSERT even when an unrelated record is excluded.
    // Known structural contradictions are errors in both modes. Unsupported
    // dependency payloads are individually inventoried, not treated as missing
    // definitions or promoted to resolved relationships.
    let eligible_defs: BTreeSet<_> = static_definitions.iter().map(|d| d.handle).collect();
    for (&handle, i) in &actual {
        if !by_id.contains_key(&i.block_header) {
            return Err(Bad("missing supplied INSERT target header"));
        }
        let target_supported = eligible_defs.contains(&i.block_header);
        let owner_supported = match i.owner {
            Some(owner) => {
                if !by_id.contains_key(&owner) {
                    return Err(Bad("missing supplied INSERT owner header"));
                }
                eligible_defs.contains(&owner)
            }
            None => true,
        };
        let layer = receipts
            .get(&i.layer)
            .ok_or(Bad("missing actual INSERT layer record"))?;
        if layer.object_type != 51 {
            return Err(Bad("actual INSERT layer has wrong object type"));
        }
        let layer_supported = layer.role == BlockRecordRole::ValidatedLayerIdentity;
        if (owner_supported && members.get(&handle).copied() != i.owner)
            || (target_supported && backlinks.get(&handle).copied() != Some(i.block_header))
        {
            return Err(Bad(
                "supplied membership or backlink disagrees with actual INSERT",
            ));
        }
        if !target_supported || !owner_supported || !layer_supported {
            excluded(
                receipts
                    .get_mut(&handle)
                    .ok_or(Bad("missing actual INSERT receipt"))?,
                "actual INSERT references an explicitly excluded header or layer",
            );
        }
    }
    // Even a diagnostic with unrelated exclusions must reject a cycle
    // proved entirely by eligible decoded references. Do not traverse an
    // excluded owner, target or layer; its receipt already explains the
    // unavailable dependency. The checked subgraph is never exposed as
    // resolved when any record remains excluded.
    let eligible_insert_recs = insert_recs
        .into_iter()
        .filter(|r| receipts[&r.handle].role == BlockRecordRole::DecodedStaticInsert)
        .collect::<Vec<_>>();
    let checked_graph = if static_definitions.is_empty() {
        None
    } else {
        Some(read_public_block_references(
            LogicalAdmission::VerifiedUnprotected,
            version,
            &static_definitions,
            &layer_ids,
            &eligible_insert_recs,
        )?)
    };
    let reference_graph = if receipts
        .values()
        .any(|r| r.role == BlockRecordRole::Excluded)
    {
        None
    } else {
        if backlinks.len() != actual.len() {
            return Err(Bad("missing actual INSERT backlink receipt"));
        }
        checked_graph
    };
    Ok(SuppliedBlockMetadataInventory {
        source_id,
        version,
        supplied_headers: by_id,
        receipts: receipts.into_values().collect(),
        reference_graph,
    })
}

/// Strict *supplied reference subgraph* reconciliation, not strict native
/// drawing import. No result for unsupported/unassigned identities.
pub fn reconcile_supplied_block_metadata(
    admission: LogicalAdmission,
    version: DwgVersion,
    source_id: u64,
    headers: &[SuppliedBlockHeader],
    records: &[SourcedPlainBlockRecord<'_>],
) -> R<SuppliedBlockMetadataInventory> {
    let result = inspect_supplied_block_metadata(admission, version, source_id, headers, records)?;
    if !result.is_supplied_reference_subgraph_reconciled() {
        return Err(Uns("incomplete supplied block reference subgraph"));
    }
    Ok(result)
}

#[cfg(test)]
#[path = "public_block_header_evidence_tests.rs"]
mod tests;
