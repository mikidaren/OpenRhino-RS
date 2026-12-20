use super::*;
use DwgUnitsPolicy::{Explicit, RequireInsunits};
use LogicalAdmission::VerifiedUnprotected as Plain;
fn evidence(id: u64, value: u16) -> PublicUnitEvidence {
    PublicUnitEvidence {
        source_field_id: id,
        insunits: value,
    }
}

#[test]
fn public_metadata_exact_units_and_provenance() {
    for (raw, unit, n, d) in [
        (1, DwgUnits::Inches, 127, 5000),
        (2, DwgUnits::Feet, 381, 1250),
        (4, DwgUnits::Millimetres, 1, 1000),
        (6, DwgUnits::Metres, 1, 1),
    ] {
        let fields = [evidence(11, raw), evidence(13, raw)];
        let out = resolve_public_units(Plain, &fields, RequireInsunits).unwrap();
        assert_eq!(out.units, unit);
        assert_eq!(
            out.metres_per_unit,
            ExactMetresScale {
                numerator: n,
                denominator: d
            }
        );
        assert_eq!(out.evidence, fields);
        assert_eq!(out.origin, UnitResolutionOrigin::SourceDeclaration);
        assert_eq!(
            resolve_public_units(Plain, &fields, Explicit(unit))
                .unwrap()
                .origin,
            UnitResolutionOrigin::SourceDeclarationConfirmedByCaller
        );
    }
}

#[test]
fn public_metadata_missing_and_unitless_need_explicit_policy() {
    for fields in [vec![], vec![evidence(1, 0)]] {
        assert_eq!(
            resolve_public_units(Plain, &fields, RequireInsunits),
            Err(PublicMetadataError::UnitsRequired)
        );
        let out = resolve_public_units(Plain, &fields, Explicit(DwgUnits::Feet)).unwrap();
        assert_eq!(
            out.origin,
            if fields.is_empty() {
                UnitResolutionOrigin::ExplicitForMissingSource
            } else {
                UnitResolutionOrigin::ExplicitForUnitlessSource
            }
        );
        assert_eq!(out.evidence, fields);
    }
}

#[test]
fn public_metadata_never_overrides_conflicts_or_unknown_codes() {
    let fields = [evidence(1, 4), evidence(2, 6)];
    assert_eq!(
        resolve_public_units(Plain, &fields, Explicit(DwgUnits::Metres)),
        Err(PublicMetadataError::ConflictingDeclarations {
            first: fields[0],
            second: fields[1]
        })
    );
    assert!(matches!(
        resolve_public_units(
            Plain,
            &[evidence(1, 0), evidence(2, 6)],
            Explicit(DwgUnits::Metres)
        ),
        Err(PublicMetadataError::ConflictingDeclarations { .. })
    ));
    assert_eq!(
        resolve_public_units(Plain, &[evidence(3, 99)], Explicit(DwgUnits::Metres)),
        Err(PublicMetadataError::UnsupportedInsunits {
            source_field_id: 3,
            value: 99
        })
    );
    assert_eq!(
        resolve_public_units(Plain, &[evidence(1, 4)], Explicit(DwgUnits::Metres)),
        Err(PublicMetadataError::ConflictingExplicitUnits {
            declared: DwgUnits::Millimetres,
            explicit: DwgUnits::Metres
        })
    );
}

#[test]
fn public_metadata_bounds_and_admission_are_fail_closed() {
    assert_eq!(
        resolve_public_units(LogicalAdmission::Protected, &[], Explicit(DwgUnits::Metres)),
        Err(PublicMetadataError::ProtectedInput)
    );
    assert_eq!(
        resolve_public_units(
            LogicalAdmission::Unverified,
            &[],
            Explicit(DwgUnits::Metres)
        ),
        Err(PublicMetadataError::UnverifiedInput)
    );
    assert_eq!(
        resolve_public_units(Plain, &[evidence(0, 6)], RequireInsunits),
        Err(PublicMetadataError::InvalidEvidenceId)
    );
    assert_eq!(
        resolve_public_units(Plain, &[evidence(3, 6), evidence(3, 6)], RequireInsunits),
        Err(PublicMetadataError::DuplicateEvidenceId(3))
    );
    let fields: Vec<_> = (1..=33).map(|i| evidence(i, 6)).collect();
    assert_eq!(
        resolve_public_units(Plain, &fields, RequireInsunits),
        Err(PublicMetadataError::EvidenceLimit)
    );
    assert!(resolve_public_units(Plain, &fields[..32], RequireInsunits).is_ok());
}
