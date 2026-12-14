fn main() {
    #[cfg(feature = "app")]
    if std::env::args().nth(1).as_deref() == Some("--body") {
        let input = std::io::read_to_string(std::io::stdin()).expect("canonical JSON on stdin");
        println!("{}", openrhino_nurbs::brep::body_command_json(&input));
        return;
    }
    let input = std::env::args().nth(1).expect("one synthetic JSON request");
    #[cfg(feature = "app")]
    println!("{}", openrhino_nurbs::brep::prism_command_json(&input));
    #[cfg(not(feature = "app"))]
    println!("{}", kernel_smoke::evaluate(&input));
}
