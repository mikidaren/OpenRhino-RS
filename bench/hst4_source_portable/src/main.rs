use std::io::Write;
fn main() {
    std::io::stdout()
        .write_all(&hst4_source_portable::run())
        .unwrap();
}
