use super::*;
#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    #[allow(unused_imports)]
    use PinType::Curve;
    use PinType::*;
    vec![
        spec("output.data_panel", "Data Panel", Output, true,
            "Live read-only inspection of typed scalar, point, vector, plane, list and tree values. Includes counts and original paths, with bounded display only.",
            vec![input("panel", Data, None)], vec![]),
        // ---- Output (exec) ---------------------------------------------
        spec(
            "output.viewport",
            "Viewport Output",
            Output,
            false,
            "Executes: sends a geometry to the 3D viewport with a name, layer and RGB color.",
            vec![
                input("exec", Exec, None),
                input("geometry", Geometry, empty_geometry()),
                input("name", String, s("")),
                input("layer", String, s("")),
                input("r", Int, i(0)),
                input("g", Int, i(0)),
                input("b", Int, i(0)),
            ],
            vec![output("exec", Exec, None)],
        ),
        spec(
            "output.nurbs_brep",
            "NURBS B-Rep Output",
            Output,
            false,
            "Executes: sends exact B-Rep solids to the viewport (and the evaluation result), keeping them as true NURBS for STEP export rather than flattening to a mesh, with a name, layer, RGB color, opacity, roughness and metalness.",
            vec![
                input("exec", Exec, None),
                input("brep", Brep, None),
                input("name", String, s("")),
                input("layer", String, s("")),
                input("r", Int, i(0)),
                input("g", Int, i(0)),
                input("b", Int, i(0)),
                input("opacity", Float, f(-1.0)),
                input("roughness", Float, f(-1.0)),
                input("metalness", Float, f(-1.0)),
            ],
            vec![output("exec", Exec, None)],
        ),
        spec(
            "output.curve_preview",
            "Curve Preview",
            Output,
            false,
            "Executes: sends a curve to the viewport as a preview line.",
            vec![
                input("exec", Exec, None),
                input("curve", Curve, empty_curve()),
            ],
            vec![output("exec", Exec, None)],
        ),
        spec(
            "output.export_step",
            "Export STEP",
            Output,
            false,
            "Executes: records a STEP export path in the evaluation result.",
            vec![
                input("exec", Exec, None),
                input("path", String, s("")),
            ],
            vec![output("exec", Exec, None)],
        ),
    ]
}
