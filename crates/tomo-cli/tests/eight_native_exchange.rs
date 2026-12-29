//! A single actual material model, three independent native exchange paths.
#[path = "support/eight_native_fixture.rs"]
mod fixture;
#[path = "support/eight_exchange_ifc.rs"]
mod ifc;
#[path = "support/eight_native_3dm.rs"]
mod rhino;
#[path = "support/eight_native_step.rs"]
mod step;

use std::{fs, path::Path, time::{SystemTime, UNIX_EPOCH}};

fn verify_variant(compound_roof: bool) {
    let root = std::env::temp_dir().join(format!("tomo-eight-exchange-{}-{}",
        std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let source_dir = root.join("source");
    fixture::generate(&source_dir, compound_roof);
    let source = source_dir.join("source.json");
    let bytes = fs::read(&source).unwrap();
    let mapping = source_dir.join("mapping.json");
    let ifc_dir = root.join("ifc");
    let rhino_dir = root.join("rhino");
    fs::create_dir(&ifc_dir).unwrap();
    fs::create_dir(&rhino_dir).unwrap();
    ifc::verify(&ifc_dir, &source, &mapping);
    let rhino_receipt = rhino::verify(Path::new(env!("CARGO_BIN_EXE_tomo3d")), &rhino_dir, &source);
    println!("Rhino witness: {rhino_receipt}");
    let step_receipt = step::verify(&source_dir).unwrap();
    println!("STEP witness: {step_receipt}");
    assert_eq!(step_receipt["body_count"], 11);
    assert_eq!(step_receipt["layer_count"], 8);
    assert_eq!(fs::read(&source).unwrap(), bytes);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn eight_architectural_classes_share_one_native_document_and_cold_exchange() {
    verify_variant(false);
}

#[test]
fn same_eight_classes_with_compound_concave_roof_cold_exchange() {
    verify_variant(true);
}
