use super::*;

#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::{List, Math};
    use PinType::*;

    let xyz = v(1., 0., 0.);
    let y = v(0., 1., 0.);
    let z = v(0., 0., 1.);
    let zero = v(0., 0., 0.);
    let binary = || vec![input("a", Vec3, xyz.clone()), input("b", Vec3, y.clone())];
    let vector = || output("vec", Vec3, None);
    let vector_in = || input("vec", Vec3, xyz.clone());
    let number = |id| output(id, Float, None);
    let mut nodes = Vec::new();

    for (kind, name, axis) in [
        ("vector.unit_x", "Unit X", "X"),
        ("vector.unit_y", "Unit Y", "Y"),
        ("vector.unit_z", "Unit Z", "Z"),
    ] {
        nodes.push(spec(
            kind,
            name,
            Math,
            true,
            &format!("Scales the world {axis} direction by a signed factor."),
            vec![input("factor", Float, f(1.))],
            vec![vector()],
        ));
    }
    nodes.extend([
        spec("vector.between_points", "Vector 2Pt", Math, true,
            "Forms end minus start, optionally unitized; length remains the point distance.",
            vec![input("start", Vec3, zero.clone()), input("end", Vec3, xyz.clone()), input("unitize", Bool, b(false))],
            vec![vector(), number("length")]),
        spec("vector.display", "Vector Display", Math, true,
            "Read-only world-space vectors at base points; matches lists by repeating the shorter last item. No geometry or data output.",
            vec![input("base", Vec3List, Some(PinValue::Vec3List(vec![tomo_geom::Vec3::zero()]))),
                 input("vector", Vec3List, Some(PinValue::Vec3List(vec![tomo_geom::Vec3::unit_x()])))], vec![]),
        spec("vector.add", "Vector Addition", Math, true, "Adds two vectors component by component.",
            binary(), vec![vector()]),
        spec("vector.subtract", "Vector Subtraction", Math, true, "Subtracts B from A.",
            binary(), vec![vector()]),
        spec("vector.dot", "Dot Product", Math, true, "Returns A dot B without normalizing either vector.",
            binary(), vec![number("dot")]),
        spec("vector.cross", "Cross Product", Math, true, "Returns the right-handed A cross B without normalizing.",
            binary(), vec![vector()]),
        spec("vector.length", "Vector Length", Math, true, "Measures the Euclidean length of a vector.",
            vec![vector_in()], vec![number("length")]),
        spec("vector.unitize", "Unitize Vector", Math, true, "Keeps the vector direction and sets its length to one.",
            vec![vector_in()], vec![vector()]),
        spec("vector.amplitude", "Amplitude", Math, true, "Sets a vector's length; a negative value reverses direction.",
            vec![vector_in(), input("length", Float, f(1.))], vec![vector()]),
        spec("vector.angle", "Vector Angle", Math, true,
            "Measures the smaller angle between two vectors in radians and degrees.",
            binary(), vec![number("angle_rad"), number("angle_deg")]),
        spec("vector.rotate", "Rotate Vector", Math, true,
            "Turns a vector about a nonzero axis using a right-handed angle in degrees.",
            vec![vector_in(), input("axis", Vec3, z), input("angle_deg", Float, f(90.))], vec![vector()]),
        spec("plane.construct", "Construct Plane", Math, true,
            "Builds an orthonormal frame from an origin and two nonparallel directions.",
            vec![input("origin", Vec3, zero.clone()), input("x_axis", Vec3, xyz.clone()), input("y_axis", Vec3, y.clone())],
            vec![output("plane", Plane, None)]),
        spec("plane.deconstruct", "Deconstruct Plane", Math, true,
            "Gets the origin and right-handed axes of a plane.", vec![input("plane", Plane, None)],
            ["origin", "x_axis", "y_axis", "normal"].into_iter().map(|id| output(id, Vec3, None)).collect()),
        spec("plane.closest_point", "Plane Closest Point", Math, true,
            "Projects a point onto the plane and returns UV coordinates and signed normal distance.",
            vec![input("point", Vec3, zero), input("plane", Plane, None)],
            vec![output("point", Vec3, None), number("u"), number("v"), number("signed_distance")]),
        spec("list.vectors_between_points", "Vector 2Pt List", List, true,
            "Pairs start and end points by index, repeating the last item of the shorter nonempty list.",
            vec![input("starts", Vec3List, empty_vec3_list()), input("ends", Vec3List, empty_vec3_list())],
            vec![output("vectors", Vec3List, empty_vec3_list())]),
        spec("list.vector_lengths", "Vector Length List", List, true,
            "Measures each vector in order.", vec![input("vectors", Vec3List, empty_vec3_list())],
            vec![output("lengths", FloatList, empty_float_list())]),
        spec("tree.vector_lengths", "Vector Length Tree", List, true,
            "Measures every vector without losing branch paths or empty branches.",
            vec![input("vectors", Vec3Tree, Some(PinValue::Vec3Tree(vec![])))],
            vec![output("lengths", FloatTree, Some(PinValue::FloatTree(vec![])))]),
    ]);
    nodes
}
