use std::io::{Read, Write};
fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    std::io::stdout()
        .write_all(&i4_model_portable::run(&s))
        .unwrap();
}
