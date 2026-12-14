fn main() {
    let input = std::env::args().nth(1).expect("one synthetic JSON request");
    #[cfg(feature = "app")]
    println!("{}", openrhino_nurbs::brep::prism_command_json(&input));
    #[cfg(not(feature = "app"))]
    println!("{}", kernel_smoke::evaluate(&input));
}
