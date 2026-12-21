use std::io::{Read, Write};
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    if args.get(1).is_some_and(|x| x == "--author-skp") {
        let out = std::path::Path::new(&args[2]);
        std::fs::create_dir(out).unwrap();
        for v in ["proper", "reflection", "double-reflection"] {
            std::fs::write(
                out.join(format!("authored-{v}.skp")),
                j2_io_portable::author_skp(v),
            )
            .unwrap();
        }
        return;
    }
    if args.get(1).is_some_and(|x| x == "--export-skp") {
        let output = std::path::Path::new(&args[3]);
        std::fs::create_dir(output).unwrap();
        println!(
            "{}",
            serde_json::to_string(&j2_io_portable::native_skp_exports(
                std::path::Path::new(&args[2]),
                output
            ))
            .unwrap()
        );
        return;
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    std::io::stdout()
        .write_all(&j2_io_portable::run(&input))
        .unwrap()
}
