//! Reference graph for separately supplied, unprotected AcDb INSERT records.
//! Binary entity layout: ODA Open Design Specification for .dwg, §20.4.9.
//! The caller supplies the BLOCK_HEADER identities, names and base points
//! from the same drawing. This is not a BLOCK_HEADER or container decoder.
//! Retain transforms as native parameters, not sampled geometry or matrices.
use super::object_directory::LogicalAdmission;
use super::{object_record, Bad, Bits, DwgNativeError, DwgVersion, PlainDwgRecord, Uns};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const LIMIT: usize = 32_768;

#[path = "public_block_header_evidence.rs"]
pub mod header_evidence;

#[derive(Debug, Clone, PartialEq)]
pub struct StaticBlockDefinition {
    pub handle: u64,
    pub name: String,
    /// Authored drawing units, in block-local coordinates.
    pub base_point: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct StaticInsert {
    pub handle: u64,
    /// None means model space; otherwise this INSERT belongs to a definition.
    pub owner: Option<u64>,
    pub block_header: u64,
    pub layer: u64,
    /// Source units, default OCS (+Z) only.
    pub insertion: [f64; 3],
    pub scale: [f64; 3],
    pub rotation_radians: f64,
}

#[derive(Debug, PartialEq)]
pub struct PublicBlockReferenceGraph {
    pub definitions: BTreeMap<u64, StaticBlockDefinition>,
    pub references: BTreeMap<u64, StaticInsert>,
}

fn handle(r: &mut Bits<'_>, code: u8) -> Result<u64, DwgNativeError> {
    let (actual, value) = r.handle()?;
    if actual != code {
        return Err(Uns("nonabsolute or unexpected INSERT handle reference"));
    }
    if value == 0 {
        return Err(Bad("null INSERT handle reference"));
    }
    Ok(value)
}

fn read_insert(
    version: DwgVersion,
    rec: &PlainDwgRecord<'_>,
) -> Result<StaticInsert, DwgNativeError> {
    let (end, mut r, total) = object_record(rec.bytes, 0)?;
    if end != rec.bytes.len() {
        return Err(Bad("trailing bytes after INSERT record"));
    }
    if r.ot()? != 7 {
        return Err(Uns("expected native static INSERT record"));
    }
    if rec.handle == 0 || r.handle()? != (0, rec.handle) {
        return Err(Bad("INSERT identity mismatch"));
    }
    if r.bs()? != 0 || r.take(1)? != 0 {
        return Err(Uns("extended INSERT or preview data"));
    }
    let explicit_owner = match r.pair()? {
        0 => true,
        2 => false,
        1 => return Err(Uns("paper-space INSERT")),
        _ => return Err(Bad("reserved INSERT owner mode")),
    };
    if r.bl()? != 0 || r.take(1)? != 1 || (version != DwgVersion::R2010 && r.take(1)? != 0) {
        return Err(Uns("INSERT reactor, extension dictionary or data store"));
    }
    if r.bs()? > 511 {
        return Err(Uns("extended INSERT color"));
    }
    r.bd()?; // Common scale for linetype, not block geometry.
    if r.take(6)? != 0 || r.take(8)? != 0 || r.take(3)? != 0 {
        return Err(Uns("nondefault INSERT entity style handles"));
    }
    r.bs()?;
    r.take(8)?;
    let insertion = [r.bd()?, r.bd()?, r.bd()?];
    let scale = match r.pair()? {
        3 => [1.; 3],
        1 => [1., r.dd(1.)?, r.dd(1.)?],
        2 => [r.rd()?; 3],
        _ => {
            let x = r.rd()?;
            [x, r.dd(x)?, r.dd(x)?]
        }
    };
    if scale.contains(&0.) {
        return Err(Uns("singular INSERT scale"));
    }
    let rotation_radians = r.bd()?;
    if [r.bd()?, r.bd()?, r.bd()?] != [0., 0., 1.] {
        return Err(Uns("nondefault INSERT extrusion"));
    }
    if r.take(1)? != 0 || r.take(1)? != 0 {
        return Err(Uns("attributed INSERT or INSERT string stream"));
    }
    if r.i != r.end {
        return Err(Bad("INSERT data/handle boundary"));
    }
    r.end = total;
    let owner = if explicit_owner {
        Some(handle(&mut r, 4)?)
    } else {
        None
    };
    let layer = handle(&mut r, 5)?;
    let block_header = handle(&mut r, 5)?;
    if r.end - r.i >= 8 {
        return Err(Bad("trailing INSERT handles"));
    }
    Ok(StaticInsert {
        handle: rec.handle,
        owner,
        block_header,
        layer,
        insertion,
        scale,
        rotation_radians,
    })
}

/// Atomically resolve static INSERTs without expanding even one occurrence.
/// Validates a *reference subgraph*, not the completeness of a DWG drawing.
/// Supplied definitions and layer handle inventory must be from the same
/// source and must already exclude xrefs and dynamic definitions. Geometry
/// under those handles is not decoded here. Output is source-handle ordered.
pub fn read_public_block_references(
    admission: LogicalAdmission,
    version: DwgVersion,
    definitions: &[StaticBlockDefinition],
    layers: &[u64],
    records: &[PlainDwgRecord<'_>],
) -> Result<PublicBlockReferenceGraph, DwgNativeError> {
    if admission != LogicalAdmission::VerifiedUnprotected {
        return Err(Uns(
            "block references require verified unprotected logical input",
        ));
    }
    if definitions
        .len()
        .saturating_add(layers.len())
        .saturating_add(records.len())
        > LIMIT
    {
        return Err(DwgNativeError::ResourceLimit);
    }
    let mut ids = BTreeSet::new();
    let mut by_id = BTreeMap::new();
    for d in definitions {
        if d.handle == 0
            || !ids.insert(d.handle)
            || d.name.is_empty()
            || d.name.len() > 1024
            || d.name.chars().any(char::is_control)
            || !d.base_point.iter().all(|v| v.is_finite())
        {
            return Err(Bad("invalid or duplicate block definition"));
        }
        by_id.insert(d.handle, d.clone());
    }
    let mut layer_ids = BTreeSet::new();
    for &layer in layers {
        if layer == 0 || !ids.insert(layer) {
            return Err(Bad("invalid or duplicate block graph layer"));
        }
        layer_ids.insert(layer);
    }
    let mut refs = BTreeMap::new();
    let mut outgoing = BTreeMap::<u64, Vec<u64>>::new();
    let mut degree = BTreeMap::from_iter(by_id.keys().map(|h| (*h, 0usize)));
    let mut nbytes = 0usize;
    for rec in records {
        nbytes = nbytes
            .checked_add(rec.bytes.len())
            .ok_or(DwgNativeError::ResourceLimit)?;
        if nbytes > 16 * 1024 * 1024 {
            return Err(DwgNativeError::ResourceLimit);
        }
        if !ids.insert(rec.handle) {
            return Err(Bad("duplicate INSERT graph identity"));
        }
        let i = read_insert(version, rec)?;
        if !layer_ids.contains(&i.layer) || !by_id.contains_key(&i.block_header) {
            return Err(Bad("unresolved INSERT layer or target"));
        }
        if let Some(owner) = i.owner {
            if !by_id.contains_key(&owner) {
                return Err(Bad("unresolved INSERT owner"));
            }
            outgoing.entry(owner).or_default().push(i.block_header);
            *degree
                .get_mut(&i.block_header)
                .ok_or(Bad("unresolved INSERT target"))? += 1;
        }
        refs.insert(i.handle, i);
    }
    // Iterative: a long legal chain need not consume the call stack. Parallel
    // edges (two uses of the same definition) remain independent occurrences.
    let mut q: VecDeque<_> = degree
        .iter()
        .filter_map(|(&h, &n)| (n == 0).then_some(h))
        .collect();
    let mut visited = 0;
    while let Some(parent) = q.pop_front() {
        visited += 1;
        if let Some(children) = outgoing.get(&parent) {
            for h in children {
                let n = degree
                    .get_mut(h)
                    .ok_or(Bad("unresolved nested INSERT target"))?;
                *n -= 1;
                if *n == 0 {
                    q.push_back(*h);
                }
            }
        }
    }
    if visited != by_id.len() {
        return Err(Bad("cyclic nested INSERT definitions"));
    }
    Ok(PublicBlockReferenceGraph {
        definitions: by_id,
        references: refs,
    })
}

#[cfg(test)]
#[path = "public_blocks_tests.rs"]
mod tests;
