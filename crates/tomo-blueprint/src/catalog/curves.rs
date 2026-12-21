use super::*;
#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    #[allow(unused_imports)]
    use PinType::Curve;
    use PinType::*;
    vec![
        // ---- Curve (pure) ----------------------------------------------
        spec(
            "curve.line",
            "Line",
            NodeCategory::Curve,
            true,
            "Pure node creating a straight line curve between start and end.",
            vec![
                input("start", Vec3, v(0.0, 0.0, 0.0)),
                input("end", Vec3, v(1.0, 0.0, 0.0)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.circle",
            "Circle",
            NodeCategory::Curve,
            true,
            "Pure node creating a closed circular curve in the XY plane at a center.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(5.0)),
                input("segments", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.rectangle",
            "Rectangle",
            NodeCategory::Curve,
            true,
            "Pure node creating a closed rectangular curve in the XY plane at a center.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("width", Float, f(10.0)),
                input("depth", Float, f(10.0)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.polygon",
            "Polygon",
            NodeCategory::Curve,
            true,
            "Pure node creating a closed regular polygon curve at a center.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(5.0)),
                input("sides", Int, i(6)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.arc",
            "Arc",
            NodeCategory::Curve,
            true,
            "Pure node creating an arc curve between start and end angles in degrees.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(5.0)),
                input("start_deg", Float, f(0.0)),
                input("end_deg", Float, f(180.0)),
                input("segments", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.helix",
            "Helix",
            NodeCategory::Curve,
            true,
            "Pure node creating a helical curve rising along Z.",
            vec![
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(3.0)),
                input("height", Float, f(10.0)),
                input("turns", Float, f(3.0)),
                input("segments", Int, i(64)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.nurbs_wave",
            "NURBS Wave",
            NodeCategory::Curve,
            true,
            "Pure node creating a smooth wavy arch (rib) curve from cubic NURBS control points.",
            vec![
                input("span", Float, f(12.0)),
                input("height", Float, f(4.0)),
                input("amplitude", Float, f(0.5)),
                input("samples", Int, i(48)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.arc_plane",
            "Arc on Plane",
            NodeCategory::Curve,
            true,
            "Pure node creating an arc curve on an arbitrary construction plane.",
            vec![
                input("plane", Plane, None),
                input("radius", Float, f(5.0)),
                input("start_deg", Float, f(0.0)),
                input("end_deg", Float, f(180.0)),
                input("segments", Int, i(24)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.circle_plane",
            "Circle on Plane",
            NodeCategory::Curve,
            true,
            "Pure node creating a closed circular curve on an arbitrary construction plane.",
            vec![
                input("plane", Plane, None),
                input("radius", Float, f(5.0)),
                input("segments", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.rectangle_plane",
            "Rectangle on Plane",
            NodeCategory::Curve,
            true,
            "Pure node creating a closed rectangular curve on an arbitrary construction plane.",
            vec![
                input("plane", Plane, None),
                input("width", Float, f(6.0)),
                input("depth", Float, f(4.0)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.polyline",
            "Polyline",
            NodeCategory::Curve,
            true,
            "Pure node creating a polyline curve from a JSON array of [x,y,z] or {x,y,z} points.",
            vec![
                input(
                    "points_json",
                    String,
                    s("[[0,0,0],[5,0,0],[5,0,5]]"),
                ),
                input("closed", Bool, b(false)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.nurbs_points",
            "NURBS Points",
            NodeCategory::Curve,
            true,
            "Pure node creating a NURBS curve through control points parsed from a JSON array of [x,y,z] or {x,y,z} points.",
            vec![
                input(
                    "points_json",
                    String,
                    s("[[0,0,0],[2,0,3],[5,0,4],[8,0,0]]"),
                ),
                input("closed", Bool, b(false)),
                input("samples", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.rotate_axis",
            "Rotate Curve Axis",
            NodeCategory::Curve,
            true,
            "Pure node rotating a curve around an arbitrary axis through an origin.",
            vec![
                input("curve", Curve, empty_curve()),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("axis", Vec3, v(0.0, 0.0, 1.0)),
                input("angle_deg", Float, f(90.0)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
    ]
}
