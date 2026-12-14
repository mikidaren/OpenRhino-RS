// Fixture generator, never linked to the shipping WASM.
use openrhino_geom::Plane;
use openrhino_nurbs::brep::{body::BrepBody, profile::pierced::PiercedPrism, Prism};

fn main() {
    let frame = Plane::xy().try_into().unwrap();
    let slab = PiercedPrism::create(
        "slab",
        &[[0., 0.], [6., 0.], [6., 4.], [0., 4.]],
        &[[2., 1.], [4., 1.], [4., 2.], [2., 2.]],
        0.2,
    )
    .unwrap();
    let mut bodies = vec![BrepBody::from_v4(&slab, frame).unwrap()];
    for i in 1..500 {
        let name = format!("box{i:03}");
        let b = Prism::create_box(&name, [6., 4., 3.]).unwrap();
        bodies.push(BrepBody::from_box(&b, frame).unwrap());
    }
    println!("{}", serde_json::to_string(&bodies).unwrap());
}
