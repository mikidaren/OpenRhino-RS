//! Generate the same exact eight-class native fixture used by the exchange test.
#[path = "../tests/support/eight_native_fixture.rs"]
mod fixture;
fn main() {
    let mut args = std::env::args_os().skip(1);
    let output = std::path::PathBuf::from(args.next().expect("new output directory"));
    let compound = args.next().is_some_and(|arg| { assert_eq!(arg, "--compound"); true });
    fixture::generate(&output, compound);
}
