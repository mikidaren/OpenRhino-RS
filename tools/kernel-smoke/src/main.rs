fn main() {
    let input = std::env::args().nth(1).expect("one synthetic JSON request");
    println!("{}", kernel_smoke::evaluate(&input));
}
