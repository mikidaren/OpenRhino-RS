fn main() {
    let input = std::env::args().nth(1).expect("one synthetic JSON request");
    #[cfg(feature = "app")]
    println!("{}", kernel_smoke::prism_command(&input));
    #[cfg(not(feature = "app"))]
    println!("{}", kernel_smoke::evaluate(&input));
}
