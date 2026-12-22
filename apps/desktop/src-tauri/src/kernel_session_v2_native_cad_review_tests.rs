use super::*;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

const IFC: &str =
    include_str!("../../../../crates/tomo-cli/tests/fixtures/exact-legacy-wall-ifc2x3.ifc");
const SECRET: &str = "internal drawing annotation not a summary field";

fn call(host: &NativeKernelSessionV2, request: Value) -> Value {
    let reply: Value = serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

fn open(host: &NativeKernelSessionV2, document: &str) {
    call(
        host,
        json!({"protocolVersion":2,"op":"open","documentId":document}),
    );
}

fn open_active() -> NativeKernelSessionV2 {
    let host = NativeKernelSessionV2::default();
    open(&host, "review-active");
    host.set_native_cad_review_document("review-active", 0)
        .unwrap();
    host
}

fn checkpoint(host: &NativeKernelSessionV2, rev: u64) -> String {
    call(
        host,
        json!({"protocolVersion":2,"op":"checkpoint","documentId":"review-active","expectedRevision":rev}),
    )["result"]["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn drawing(lines: usize) -> Vec<u8> {
    use std::fmt::Write;
    let mut input = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
    );
    for i in 0..lines {
        writeln!(
            input,
            "0\nLINE\n5\n{:X}\n10\n0\n20\n{}\n11\n1000\n21\n{}",
            i + 16,
            i,
            i
        )
        .unwrap();
    }
    writeln!(
        input,
        "0\nTEXT\n5\nFFFF\n10\n1\n20\n1\n40\n1\n1\n{SECRET}\n0\nENDSEC\n0\nEOF"
    )
    .unwrap();
    input.into_bytes()
}

fn small_stamp(host: &NativeKernelSessionV2) -> NativeCadReviewStamp {
    host.prepare_native_cad_review("review-active", 0, NativeCadReviewInput::Dxf(drawing(1)))
        .unwrap()
        .0
}

#[test]
fn real_large_dxf_stays_native_and_consumes_once_without_geometry_write() {
    let host = open_active();
    let before = checkpoint(&host, 0);
    let raw = String::from_utf8(drawing(1200))
        .unwrap()
        .replacen(
            "0\nSECTION\n2\nENTITIES\n",
            concat!(
                "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nUNPLACED\n10\n0\n20\n0\n",
                "0\nLINE\n5\nF001\n10\n0\n20\n0\n11\n1000\n21\n500\n",
                "0\nLINE\n5\nF002\n10\n0\n20\n500\n11\n1000\n21\n0\n",
                "0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
            ),
            1,
        )
        .into_bytes();
    let (stamp, summary) = host
        .prepare_native_cad_review("review-active", 0, NativeCadReviewInput::Dxf(raw.clone()))
        .unwrap();
    let wire = serde_json::to_string(&summary).unwrap();
    assert!(wire.len() < 1024);
    assert!(!wire.contains(SECRET));
    assert!(!wire.contains("checkpoint"));
    assert_eq!(summary.exact_entities, 1200);
    assert_eq!(summary.source_omissions, 1);
    assert_eq!(summary.excluded_block_records, 2);
    assert_eq!(summary.session_omissions, 0);
    let NativeCadReviewCandidate::Dxf(dxf) = host.confirm_native_cad_review(&stamp).unwrap() else {
        panic!("expected exact native DXF");
    };
    assert_eq!(dxf.source_utf8().as_bytes(), raw);
    assert_eq!(dxf.source_bindings().len(), 1200);
    assert!(dxf.geometry().checkpoint.len() > 64 * 1024);
    let check =
        KernelSessionV2::import_checkpoint_json("native-review-test", &dxf.geometry().checkpoint)
            .unwrap();
    assert_eq!(check.entities().count(), 1200);
    assert_eq!(dxf.geometry().entity_ids.len(), 1200);
    assert!(serde_json::to_string(dxf.source_audit())
        .unwrap()
        .contains(SECRET));
    assert!(matches!(
        host.confirm_native_cad_review(&stamp),
        Err(NativeCadReviewError::UnknownStamp)
    ));
    assert_eq!(checkpoint(&host, 0), before);
}

#[test]
fn ifc_source_is_certified_and_retained_with_provenance_only_in_rust() {
    let host = open_active();
    let before = checkpoint(&host, 0);
    let (stamp, summary) = host
        .prepare_native_cad_review(
            "review-active",
            0,
            NativeCadReviewInput::Ifc(IFC.as_bytes().to_vec()),
        )
        .unwrap();
    assert_eq!(summary.format, NativeCadReviewFormat::Ifc2x3);
    assert_eq!(summary.exact_entities, 1);
    let wire = serde_json::to_string(&summary).unwrap();
    assert!(wire.len() < 1024 && !wire.contains("Synthetic Author"));
    let NativeCadReviewCandidate::Ifc(ifc) = host.confirm_native_cad_review(&stamp).unwrap() else {
        panic!("expected certified native IFC");
    };
    assert_eq!(ifc.source_spf(), IFC);
    assert_eq!(ifc.source_products().len(), 1);
    assert!(ifc.source_products()[0].body_id().starts_with("ifc2x3:"));
    assert!(ifc.matches_checkpoint(ifc.checkpoint().as_bytes()));
    assert_eq!(checkpoint(&host, 0), before);
}

#[test]
fn native_selection_and_working_plane_changes_make_pending_review_stale() {
    let host = open_active();
    let old = small_stamp(&host);
    host.note_native_cad_review_selection_change("review-active")
        .unwrap();
    assert!(matches!(
        host.confirm_native_cad_review(&old),
        Err(NativeCadReviewError::Stale)
    ));
    let current = small_stamp(&host);
    host.note_native_cad_review_plane_change("review-active")
        .unwrap();
    assert!(matches!(
        host.confirm_native_cad_review(&current),
        Err(NativeCadReviewError::Stale)
    ));
}

#[test]
fn actual_model_revision_and_close_invalidate_an_otherwise_valid_review() {
    let host = open_active();
    let old = small_stamp(&host);
    call(
        &host,
        json!({"protocolVersion":2,"op":"execute","documentId":"review-active","expectedRevision":0,
        "command":{"type":"line","id":"manual-edit","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}}),
    );
    assert!(matches!(
        host.confirm_native_cad_review(&old),
        Err(NativeCadReviewError::Stale)
    ));
    let (current, _) = host
        .prepare_native_cad_review("review-active", 1, NativeCadReviewInput::Dxf(drawing(1)))
        .unwrap();
    call(
        &host,
        json!({"protocolVersion":2,"op":"close","documentId":"review-active","expectedRevision":1}),
    );
    assert!(matches!(
        host.confirm_native_cad_review(&current),
        Err(NativeCadReviewError::Stale)
    ));
}

#[test]
fn same_name_in_another_registry_and_focus_away_and_back_are_not_the_same_authority() {
    let host = open_active();
    let other = open_active();
    let ours = small_stamp(&host);
    let theirs = small_stamp(&other);
    assert!(matches!(
        other.confirm_native_cad_review(&ours),
        Err(NativeCadReviewError::UnknownStamp)
    ));
    assert!(other.confirm_native_cad_review(&theirs).is_ok());
    open(&host, "review-other");
    host.set_native_cad_review_document("review-other", 0)
        .unwrap();
    host.set_native_cad_review_document("review-active", 0)
        .unwrap();
    assert!(matches!(
        host.confirm_native_cad_review(&ours),
        Err(NativeCadReviewError::Stale)
    ));
}

#[test]
fn invalid_or_oversized_sources_never_block_valid_review_and_valid_pending_is_reserved() {
    let host = open_active();
    assert!(matches!(
        host.prepare_native_cad_review(
            "review-active",
            0,
            NativeCadReviewInput::Dxf(vec![0; MAX_NATIVE_DXF_REVIEW_BYTES + 1])
        ),
        Err(NativeCadReviewError::InputBudget)
    ));
    assert!(matches!(
        host.prepare_native_cad_review(
            "review-active",
            0,
            NativeCadReviewInput::Ifc(b"unproved file".to_vec())
        ),
        Err(NativeCadReviewError::SourceRejected)
    ));
    assert!(matches!(host.prepare_native_cad_review("review-active", 0,
        NativeCadReviewInput::Dxf(b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDSEC\n0\nEOF\n".to_vec())), Err(NativeCadReviewError::SourceRejected)));
    let old = small_stamp(&host);
    assert!(matches!(
        host.prepare_native_cad_review("review-active", 0, NativeCadReviewInput::Dxf(drawing(1))),
        Err(NativeCadReviewError::Busy)
    ));
    host.cancel_native_cad_review(&old).unwrap();
    assert!(matches!(
        host.confirm_native_cad_review(&old),
        Err(NativeCadReviewError::UnknownStamp)
    ));
    assert!(host.confirm_native_cad_review(&small_stamp(&host)).is_ok());
}

#[test]
fn read_only_preparation_does_not_hold_model_lock_and_late_result_cannot_replace_other_scope() {
    let host = open_active();
    let start = Instant::now();
    let original = host.begin_review("review-active", 0, || start).unwrap();
    assert!(host.0.try_lock().is_ok());
    let source = || NativeCadReviewInput::Dxf(drawing(1));
    host.note_native_cad_review_selection_change("review-active")
        .unwrap();
    assert!(matches!(
        host.begin_review("review-active", 0, || start),
        Err(NativeCadReviewError::Busy)
    ));
    assert!(matches!(
        host.finish_review(original, source().prepare().unwrap(), || start),
        Err(NativeCadReviewError::Stale)
    ));
    let current = host.begin_review("review-active", 0, || start).unwrap();
    drop(current); // aborted parsing must not permanently hold the slot
    let replacement = host.begin_review("review-active", 0, || start).unwrap();
    let (stamp, _) = host
        .finish_review(replacement, source().prepare().unwrap(), || start)
        .unwrap();
    assert!(host.confirm_native_cad_review(&stamp).is_ok());
}

#[test]
fn expiry_bounds_both_late_parser_publication_and_confirmation() {
    let host = open_active();
    let now = Instant::now();
    let ticket = host.begin_review("review-active", 0, || now).unwrap();
    let source = || NativeCadReviewInput::Dxf(drawing(1)).prepare().unwrap();
    assert!(matches!(
        host.finish_review(ticket, source(), || now + NATIVE_REVIEW_LIFETIME),
        Err(NativeCadReviewError::Stale)
    ));
    let ticket = host.begin_review("review-active", 0, || now).unwrap();
    let (stamp, _) = host.finish_review(ticket, source(), || now).unwrap();
    assert!(matches!(
        host.confirm_review_at(&stamp, || now + NATIVE_REVIEW_LIFETIME),
        Err(NativeCadReviewError::Stale)
    ));
    assert!(host.confirm_native_cad_review(&small_stamp(&host)).is_ok());
}
