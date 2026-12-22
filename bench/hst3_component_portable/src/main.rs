use std::io::Write;
fn main() {
    std::io::stdout()
        .write_all(&hst3_component_portable::run())
        .unwrap();
}
