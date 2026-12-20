//! Unit evidence for one already-public logical drawing, not a DWG header reader.
//!
//! The caller supplies document-level INSUNITS fields obtained independently of
//! this module. Evidence IDs identify those supplied fields; they are not proof
//! of authenticity. Block-local units must not be passed as document declarations.
//! No input bytes are decoded, no units inferred from geometry, and no coordinate
//! rounding or conversion is performed here.
use super::object_directory::{DwgUnitsPolicy, LogicalAdmission};
use super::DwgUnits;
use std::collections::BTreeSet;

const MAX_EVIDENCE: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicUnitEvidence {
    /// Nonzero caller-owned identity of the original metadata field.
    pub source_field_id: u64,
    /// Unchanged value of the supplied document's INSUNITS field.
    pub insunits: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublicMetadataError {
    ProtectedInput,
    UnverifiedInput,
    EvidenceLimit,
    InvalidEvidenceId,
    DuplicateEvidenceId(u64),
    UnsupportedInsunits {
        source_field_id: u64,
        value: u16,
    },
    ConflictingDeclarations {
        first: PublicUnitEvidence,
        second: PublicUnitEvidence,
    },
    UnitsRequired,
    ConflictingExplicitUnits {
        declared: DwgUnits,
        explicit: DwgUnits,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitResolutionOrigin {
    SourceDeclaration,
    SourceDeclarationConfirmedByCaller,
    ExplicitForMissingSource,
    ExplicitForUnitlessSource,
}

/// Reduced exact rational metres per source unit. This is not a promise that
/// conversion of arbitrary binary64 coordinates to metres is exactly representable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExactMetresScale {
    pub numerator: u32,
    pub denominator: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPublicUnits {
    pub units: DwgUnits,
    pub metres_per_unit: ExactMetresScale,
    pub origin: UnitResolutionOrigin,
    /// All supplied evidence, preserving the caller's original order and values.
    pub evidence: Vec<PublicUnitEvidence>,
}

fn declared(e: PublicUnitEvidence) -> Result<Option<DwgUnits>, PublicMetadataError> {
    match e.insunits {
        0 => Ok(None),
        1 => Ok(Some(DwgUnits::Inches)),
        2 => Ok(Some(DwgUnits::Feet)),
        4 => Ok(Some(DwgUnits::Millimetres)),
        6 => Ok(Some(DwgUnits::Metres)),
        value => Err(PublicMetadataError::UnsupportedInsunits {
            source_field_id: e.source_field_id,
            value,
        }),
    }
}

fn scale(units: DwgUnits) -> ExactMetresScale {
    let (numerator, denominator) = match units {
        DwgUnits::Metres => (1, 1),
        DwgUnits::Millimetres => (1, 1000),
        DwgUnits::Inches => (127, 5000),
        DwgUnits::Feet => (381, 1250),
    };
    ExactMetresScale {
        numerator,
        denominator,
    }
}

/// Resolve a bounded set of claims about the same document-level source field.
/// Contradictory declarations never select a winner, even with an explicit unit.
/// Unknown nonzero codes never turn into a caller override. This does not open a
/// complete DWG or certify the provenance supplied by the caller.
pub fn resolve_public_units(
    admission: LogicalAdmission,
    evidence: &[PublicUnitEvidence],
    policy: DwgUnitsPolicy,
) -> Result<ResolvedPublicUnits, PublicMetadataError> {
    match admission {
        LogicalAdmission::Protected => return Err(PublicMetadataError::ProtectedInput),
        LogicalAdmission::Unverified => return Err(PublicMetadataError::UnverifiedInput),
        LogicalAdmission::VerifiedUnprotected => {}
    }
    if evidence.len() > MAX_EVIDENCE {
        return Err(PublicMetadataError::EvidenceLimit);
    }
    let mut ids = BTreeSet::new();
    for &e in evidence {
        if e.source_field_id == 0 {
            return Err(PublicMetadataError::InvalidEvidenceId);
        }
        if !ids.insert(e.source_field_id) {
            return Err(PublicMetadataError::DuplicateEvidenceId(e.source_field_id));
        }
        declared(e)?;
        if let Some(&first) = evidence.first() {
            if first.insunits != e.insunits {
                return Err(PublicMetadataError::ConflictingDeclarations { first, second: e });
            }
        }
    }
    let source = evidence
        .first()
        .copied()
        .map(declared)
        .transpose()?
        .flatten();
    let (units, origin) = match (source, policy) {
        (Some(declared), DwgUnitsPolicy::Explicit(explicit)) if declared != explicit => {
            return Err(PublicMetadataError::ConflictingExplicitUnits { declared, explicit });
        }
        (Some(u), DwgUnitsPolicy::Explicit(_)) => {
            (u, UnitResolutionOrigin::SourceDeclarationConfirmedByCaller)
        }
        (Some(u), DwgUnitsPolicy::RequireInsunits) => (u, UnitResolutionOrigin::SourceDeclaration),
        (None, DwgUnitsPolicy::RequireInsunits) => return Err(PublicMetadataError::UnitsRequired),
        (None, DwgUnitsPolicy::Explicit(u)) => (
            u,
            if evidence.is_empty() {
                UnitResolutionOrigin::ExplicitForMissingSource
            } else {
                UnitResolutionOrigin::ExplicitForUnitlessSource
            },
        ),
    };
    Ok(ResolvedPublicUnits {
        units,
        metres_per_unit: scale(units),
        origin,
        evidence: evidence.to_vec(),
    })
}

#[cfg(test)]
#[path = "public_metadata_tests.rs"]
mod tests;
