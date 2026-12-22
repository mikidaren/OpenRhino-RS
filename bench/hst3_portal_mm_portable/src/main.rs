use std::io::Write;
fn main() {
    std::io::stdout()
        .write_all(&hst3_portal_mm_portable::run())
        .unwrap();
}
