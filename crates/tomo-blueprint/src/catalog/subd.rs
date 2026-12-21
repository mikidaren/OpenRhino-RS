use super::*;
#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    #[allow(unused_imports)]
    use PinType::Curve;
    use PinType::*;
    vec![
        // ---- SubD (pure) -------------------------------------------------
        spec(
            "subd.box",
            "SubD Box",
            SubD,
            true,
            "Pure node creating a Rhino-style SubD box centered at a point. smooth=true shows the Catmull-Clark subdivided limit surface at level; smooth=false shows the flat control cage.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("width", Float, f(2.0)),
                input("depth", Float, f(2.0)),
                input("height", Float, f(2.0)),
                input("level", Int, i(2)),
                input("smooth", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "subd.sphere",
            "SubD Sphere",
            SubD,
            true,
            "Pure node creating a Rhino-style SubD sphere (quad-cube cage projected onto the sphere) at a center. smooth=true shows the subdivided limit surface at level; smooth=false shows the flat control cage.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(1.0)),
                input("level", Int, i(2)),
                input("smooth", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "subd.cylinder",
            "SubD Cylinder",
            SubD,
            true,
            "Pure node creating a Rhino-style SubD cylinder rising from a base point. smooth=true shows the subdivided limit surface at level; smooth=false shows the flat control cage.",
            vec![
                input("base", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(1.0)),
                input("height", Float, f(2.0)),
                input("sides", Int, i(8)),
                input("level", Int, i(2)),
                input("smooth", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "subd.torus",
            "SubD Torus",
            SubD,
            true,
            "Pure node creating a Rhino-style SubD torus around the Z axis through a center. smooth=true shows the subdivided limit surface at level; smooth=false shows the flat control cage.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("major_radius", Float, f(6.0)),
                input("minor_radius", Float, f(1.8)),
                input("u_segs", Int, i(8)),
                input("v_segs", Int, i(6)),
                input("level", Int, i(2)),
                input("smooth", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "subd.extrude_box",
            "SubD Extrude Box",
            SubD,
            true,
            "Pure node extruding one face of a SubD box control cage along its normal by distance, shown as the smooth limit surface at level.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("width", Float, f(2.0)),
                input("depth", Float, f(2.0)),
                input("height", Float, f(2.0)),
                input("face_index", Int, i(0)),
                input("distance", Float, f(1.5)),
                input("level", Int, i(2)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "subd.to_nurbs_box",
            "SubD To NURBS Box",
            SubD,
            true,
            "Pure node converting a SubD box to NURBS: to_nurbs_patches() bicubic patches become NurbsSurfaces joined in a BrepSolid, tessellated at u_steps x v_steps per patch.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("width", Float, f(2.0)),
                input("depth", Float, f(2.0)),
                input("height", Float, f(2.0)),
                input("u_steps", Int, i(8)),
                input("v_steps", Int, i(8)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
    ]
}
