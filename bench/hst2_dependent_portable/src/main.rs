use std::io::Write;
fn main() {
    std::io::stdout()
        .write_all(&hst2_dependent_portable::run())
        .unwrap();
}
