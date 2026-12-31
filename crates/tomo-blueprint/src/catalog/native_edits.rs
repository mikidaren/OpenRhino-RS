use super::*;

#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use PinType::*;
    vec![
        spec("solid.offset", "Offset Solid", NodeCategory::Solid, true,
            "Offset a supported closed native solid by a signed model distance; positive grows, negative shrinks.",
            vec![input("geometry",Geometry,empty_geometry()),input("signed_distance",Float,f(0.1))],
            vec![output("geometry",Geometry,empty_geometry())]),
        spec("transform.rectangular_array", "Rectangular Array", NodeCategory::Transform, true,
            "Native three-dimensional array along three orthogonal world steps. Axis counts include the original station; X varies fastest.",
            vec![input("geometry",Geometry,empty_geometry()),
                input("count_x",Int,i(2)),input("count_y",Int,i(2)),input("count_z",Int,i(1)),
                input("step_x",Vec3,v(3.0,0.0,0.0)),input("step_y",Vec3,v(0.0,3.0,0.0)),input("step_z",Vec3,v(0.0,0.0,3.0))],
            vec![output("geometry",Geometry,empty_geometry())]),
    ]
}
