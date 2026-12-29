//! Real AP242 workbench write and independent native cold read.
#[path = "../tests/support/eight_native_step.rs"]
mod step;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).ok_or("expected fixture directory")?);
    println!("{}", step::verify(&dir)?);
    Ok(())
}
