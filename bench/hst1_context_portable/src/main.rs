use std::io::Write;
fn main() {
    std::io::stdout()
        .write_all(&hst1_context_portable::run())
        .unwrap();
}
