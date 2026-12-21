use std::io::{Read, Write};
fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    std::io::stdout()
        .write_all(&j1_curve_portable::run(&input))
        .unwrap();
}
