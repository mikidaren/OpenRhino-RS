use std::{fmt::Write as _, time::Instant};

use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_candidate::{
        prepare_reviewed_dxf, prepare_reviewed_dxf_local_file,
        prepare_reviewed_dxf_with_source_evidence, ReviewedDxfError,
    },
    exact_dxf_profile::{source_audit::DxfSourceAuditError, ExactDxfProfileError},
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};

const MIB: usize = 1024 * 1024;
const HEADER: &str =
    "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n";

/// A multi-floor drawing ledger: independently authored survey lines plus
/// room/schedule notes. Every byte belongs to real DXF records (no padding,
/// standalone comments, or repeated header sections).
fn large_building_drawing() -> (String, usize, usize) {
    let mut out = String::with_capacity(96 * MIB);
    out.push_str(HEADER);
    const CURVES: usize = 28_000;
    for row in 0..CURVES {
        let x = 150 + (row % 200) * 3_000;
        let y = 230 + (row / 200) * 1_500;
        let end = x + 2_400;
        writeln!(
            out,
            "0\nLINE\n5\n{:X}\n8\n0\n10\n{x}\n20\n{y}\n30\n0\n11\n{end}\n21\n{y}\n31\n0",
            row + 1
        )
        .unwrap();
    }
    let mut notes = 0;
    let mut note = String::with_capacity(1000);
    while out.len() < 95 * MIB {
        let room = notes % 1_000;
        let floor = notes / 1_000 + 1;
        let x = (room % 40) * 3_000;
        let y = (room / 40) * 3_000;
        let z = floor * 3_300;
        writeln!(
            out,
            "0\nMTEXT\n5\n{:X}\n8\n0\n10\n{x}\n20\n{y}\n30\n{z}\n40\n250\n41\n3000\n71\n1",
            CURVES + notes + 1
        )
        .unwrap();
        note.clear();
        for (section, requirement) in [
            ("partition", "Confirm partition centreline, finish buildup, acoustic separation and outlet locations against the coordinated room layout."),
            ("opening", "Coordinate clear opening width, head level, closer swing, smoke seal, threshold and identification with the opening schedule."),
            ("floor", "Verify finish transitions, threshold tolerances, drainage direction, access panels and movement joints before construction."),
            ("ceiling", "Coordinate suspended ceiling service zones, bulkhead extents, grille locations, light fixtures and access above the ceiling."),
            ("handover", "Record floor datum, as-built dimensions, fire stopping, inspection status and drawing revision in the handover schedule."),
        ] {
            write!(note, "Floor {floor:03}, room {room:03}, {section}: {requirement}\\P").unwrap();
        }
        write!(
            note,
            "Building services and architectural room data sheet {notes:06}"
        )
        .unwrap();
        // ASCII MTEXT: full 250-byte group-3 chunks, final remainder in 1.
        let mut chunks = note.as_bytes().chunks_exact(250);
        for chunk in &mut chunks {
            writeln!(out, "3\n{}", std::str::from_utf8(chunk).unwrap()).unwrap();
        }
        writeln!(
            out,
            "1\n{}",
            std::str::from_utf8(chunks.remainder()).unwrap()
        )
        .unwrap();
        notes += 1;
    }
    // A late, unique marker proves the actual end of the file is parsed and
    // cold-opened, not just a budget-limited prefix.
    writeln!(
        out,
        "0\nLINE\n5\n{:X}\n8\n0\n10\n150\n20\n230\n30\n3300\n11\n2550\n21\n1730\n31\n3400\n0\nENDSEC\n0\nEOF",
        CURVES + notes + 1
    )
    .unwrap();
    (out, CURVES + 1, notes)
}

#[test]
fn industrial_dxf_review_preserves_full_source_ledger_and_cold_geometry() {
    let (source, curve_count, note_count) = large_building_drawing();
    assert!((95 * MIB..=96 * MIB).contains(&source.len()));
    let policy = ExactDxfUnitPolicy::RequireInsunits;
    assert!(matches!(
        prepare_reviewed_dxf(source.as_bytes(), policy),
        Err(ReviewedDxfError::InputBudget)
    ));
    assert!(matches!(
        prepare_reviewed_dxf_with_source_evidence(source.as_bytes(), policy),
        Err(ReviewedDxfError::Evidence(DxfSourceAuditError::Limit))
    ));
    let start = Instant::now();
    let candidate = prepare_reviewed_dxf_local_file(source.as_bytes(), policy)
        .expect("an industrial-size source is not a checkpoint-size violation");
    let elapsed = start.elapsed();
    assert_eq!(candidate.source_bytes, source.len());
    assert_eq!(candidate.source_records.len(), curve_count + note_count);
    assert_eq!(candidate.entity_ids.len(), curve_count);
    assert!(!candidate.complete_drawing);
    assert_eq!(
        candidate
            .source_records
            .iter()
            .filter(|row| row.kind == "MTEXT" && row.disposition == "omitted")
            .count(),
        note_count
    );
    assert!(candidate.session_omissions.is_empty());
    let last_row = candidate.source_records.last().unwrap();
    assert_eq!(last_row.ordinal, curve_count + note_count);
    assert_eq!(last_row.kind, "LINE");
    assert_eq!(last_row.accepted_segments, 1);
    assert_eq!(
        candidate.entity_ids.last().unwrap().entity,
        EntityIdV2(format!("dxf-{}-0", last_row.ordinal))
    );
    let cold = KernelSessionV2::import_checkpoint_json("scale-probe", &candidate.checkpoint)
        .expect("the full candidate checkpoint cold-opens");
    assert_eq!(cold.entities().count(), curve_count);
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::Line { start, end },
        ..
    }) = cold.entity(&candidate.entity_ids.last().unwrap().entity)
    else {
        panic!("last reviewed line missing from cold checkpoint");
    };
    assert!((*start - Vec3::new(0.15, 0.23, 3.3)).length() < 1e-12);
    assert!((*end - Vec3::new(2.55, 1.73, 3.4)).length() < 1e-12);
    eprintln!(
        "DXF review: {} bytes, {} source rows, {} exact curves, {} checkpoint bytes, {:.3}s",
        source.len(),
        candidate.source_records.len(),
        cold.entities().count(),
        candidate.checkpoint.len(),
        elapsed.as_secs_f64()
    );

    let malformed = &source.as_bytes()[..source.len() - 4];
    assert!(matches!(
        prepare_reviewed_dxf_local_file(malformed, policy),
        Err(ReviewedDxfError::Profile(ExactDxfProfileError::Document(_)))
    ));
}
