use super::*;
#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    #[allow(unused_imports)]
    use PinType::Curve;
    use PinType::*;
    vec![
        // ---- Panelization & louvers (pure) -------------------------------
        spec(
            "panel.shell",
            "Panel Shell",
            Solid,
            true,
            "Pure node lofting a curve list to a NURBS surface and building a thickened offset shell (tomo_nurbs::offset_surface_shell) of the given thickness; also emits the exact NURBS B-Rep of the shell.",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("thickness", Float, f(0.6)),
                input("u_divs", Int, i(32)),
                input("v_divs", Int, i(24)),
                input("degree_v", Int, i(3)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "panel.quad_grid",
            "Panel Quad Grid",
            Solid,
            true,
            "Pure node panelizing a lofted NURBS surface into a quad mullion grid with optional inset glass (tomo_nurbs::panelize_quad_grid).",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u_divs", Int, i(12)),
                input("v_divs", Int, i(8)),
                input("frame_w", Float, f(0.18)),
                input("frame_d", Float, f(0.25)),
                input("inset_glass", Bool, b(true)),
            ],
            vec![
                output("frames", Geometry, empty_geometry()),
                output("glass", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "panel.diagrid",
            "Panel Diagrid",
            Solid,
            true,
            "Pure node panelizing a lofted NURBS surface into a diamond diagrid with optional inset glass (tomo_nurbs::panelize_diagrid).",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u_divs", Int, i(14)),
                input("v_divs", Int, i(10)),
                input("strut_w", Float, f(0.22)),
                input("strut_d", Float, f(0.32)),
                input("inset_glass", Bool, b(true)),
            ],
            vec![
                output("frames", Geometry, empty_geometry()),
                output("glass", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "panel.diagrid_brep",
            "Panel Diagrid Brep",
            Solid,
            true,
            "Native diagrid on bounded planar faces with polygonal or analytic circular/arc openings, or a full revolved surface. The planar grid clips complete glass panes and frame rails to the actual outer and inner trims in the face chart, preserving world placement. Circular rim rails are exact annular-sector solids, never chords. Nonzero inset supports polygon or full-circle rims. Separate closed frame and open glass outputs.",
            vec![
                input("brep", Brep, None),
                input("u_divs", Int, i(10)),
                input("v_divs", Int, i(10)),
                input("strut_w", Float, f(0.12)),
                input("strut_d", Float, f(0.18)),
                input("inset_glass", Float, f(0.04)),
            ],
            vec![
                output("frames_brep", BrepList, None),
                output("glass_brep", BrepList, None),
                output("frames", Geometry, empty_geometry()),
                output("glass", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "panel.hex_grid",
            "Panel Hex Grid",
            Solid,
            true,
            "Pure node panelizing a lofted NURBS surface into a hexagonal grid with optional inset glass (tomo_nurbs::panelize_hex_grid).",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u_divs", Int, i(12)),
                input("v_divs", Int, i(8)),
                input("frame_w", Float, f(0.20)),
                input("frame_d", Float, f(0.28)),
                input("inset_glass", Bool, b(true)),
            ],
            vec![
                output("frames", Geometry, empty_geometry()),
                output("glass", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "panel.louvers",
            "Panel Louvers",
            Solid,
            true,
            "Pure node building kinetic breathing-facade louver blades on a lofted NURBS surface (tomo_nurbs::panelize_louvers); open_angle_deg rotates each blade about its span axis.",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u_divs", Int, i(16)),
                input("v_divs", Int, i(8)),
                input("blade_d", Float, f(0.65)),
                input("blade_t", Float, f(0.06)),
                input("open_angle_deg", Float, f(35.0)),
                input("along_u", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
    ]
}
