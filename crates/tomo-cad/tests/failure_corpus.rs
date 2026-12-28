//! Zero-panic regression tests driven by `corpus/failures/`.
use std::path::Path;

fn fixture_bytes(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/failures")
        .join(name);
    std::fs::read(&p).expect("failure corpus fixture exists")
}

#[test]
fn dxf_and_dwg_malformed_corpus_never_panics() {
    let bad_dxf = String::from_utf8_lossy(&fixture_bytes("malformed_lwpolyline_no_x.dxf")).into_owned();
    let _ = tomo_cad::inspect_dxf(&bad_dxf);
    let _ = tomo_cad::exact_curves::read_exact_dxf_document(
        &bad_dxf,
        tomo_cad::exact_curves::ExactDxfUnitPolicy::RequireInsunits,
    );

    let bad_dwg = fixture_bytes("truncated_dwg.dwg");
    assert!(tomo_cad::inspect_dwg(&bad_dwg).is_err());

    // Empty / random bytes must return Err without unwinding.
    assert!(tomo_cad::inspect_dwg(&[]).is_err());
    assert!(tomo_cad::inspect_dwg(&[0xff, 0x00, 0x13, 0x37]).is_err());
    let _ = tomo_cad::inspect_dxf("");
}
