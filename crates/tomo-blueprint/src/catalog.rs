//! The static node catalog: one [`NodeSpec`] per blueprint node kind.

use tomo_geom::{Curve, CurveKind, TriMesh, Vec3};

use crate::types::{NodeCategory, NodeSpec, PinDef, PinDirection, PinType, PinValue};

fn humanize(id: &str) -> String {
    id.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn input(id: &str, pin_type: PinType, default_value: Option<PinValue>) -> PinDef {
    PinDef {
        id: id.to_string(),
        name: humanize(id),
        pin_type,
        direction: PinDirection::Input,
        default_value,
    }
}

fn output(id: &str, pin_type: PinType, default_value: Option<PinValue>) -> PinDef {
    PinDef {
        id: id.to_string(),
        name: humanize(id),
        pin_type,
        direction: PinDirection::Output,
        default_value,
    }
}

fn f(v: f64) -> Option<PinValue> {
    Some(PinValue::Float(v))
}

fn i(v: i64) -> Option<PinValue> {
    Some(PinValue::Int(v))
}

fn b(v: bool) -> Option<PinValue> {
    Some(PinValue::Bool(v))
}

fn s(v: &str) -> Option<PinValue> {
    Some(PinValue::String(v.to_string()))
}

fn v(x: f64, y: f64, z: f64) -> Option<PinValue> {
    Some(PinValue::Vec3(Vec3::new(x, y, z)))
}

fn empty_curve() -> Option<PinValue> {
    Some(PinValue::Curve(Curve {
        points: Vec::new(),
        closed: false,
        kind: CurveKind::Polyline,
    }))
}

fn empty_geometry() -> Option<PinValue> {
    Some(PinValue::Geometry(TriMesh::new("")))
}

fn empty_float_list() -> Option<PinValue> {
    Some(PinValue::FloatList(Vec::new()))
}

fn empty_vec3_list() -> Option<PinValue> {
    Some(PinValue::Vec3List(Vec::new()))
}

fn empty_curve_list() -> Option<PinValue> {
    Some(PinValue::CurveList(Vec::new()))
}

fn empty_geometry_list() -> Option<PinValue> {
    Some(PinValue::GeometryList(Vec::new()))
}

fn spec(
    kind: &str,
    title: &str,
    category: NodeCategory,
    is_pure: bool,
    description: &str,
    inputs: Vec<PinDef>,
    outputs: Vec<PinDef>,
) -> NodeSpec {
    NodeSpec {
        kind: kind.to_string(),
        title: title.to_string(),
        category,
        is_pure,
        description: description.to_string(),
        inputs,
        outputs,
    }
}

pub fn node_catalog() -> Vec<NodeSpec> {
    // Construct one batch at a time. A single debug-build vec of every
    // spec allocated more than the default Windows executable stack.
    let mut nodes = core_nodes();
    nodes.extend(exact_and_architectural_nodes());
    nodes.extend(edit_and_output_nodes());
    nodes.extend(research_nodes());
    nodes
}

#[inline(never)]
fn core_nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    use PinType::Curve;
    use PinType::*;

    vec![
        // ---- Event ------------------------------------------------------
        spec(
            "event.on_build",
            "Event BeginBuild",
            Event,
            false,
            "Entry point of a blueprint. Fires the exec chain when the graph builds.",
            vec![],
            vec![output("exec", Exec, None)],
        ),
        // ---- Flow -------------------------------------------------------
        spec(
            "flow.branch",
            "Branch",
            Flow,
            false,
            "Executes exactly one of its two exec outputs, depending on the condition input.",
            vec![
                input("exec", Exec, None),
                input("condition", Bool, b(false)),
            ],
            vec![
                output("true_exec", Exec, None),
                output("false_exec", Exec, None),
            ],
        ),
        spec(
            "flow.sequence",
            "Sequence",
            Flow,
            false,
            "Executes its three exec outputs sequentially in pin order.",
            vec![input("exec", Exec, None)],
            vec![
                output("then_0", Exec, None),
                output("then_1", Exec, None),
                output("then_2", Exec, None),
            ],
        ),
        // ---- Input (pure) ----------------------------------------------
        spec(
            "input.float_slider",
            "Float Slider",
            Input,
            true,
            "Pure float parameter. Configure value/min/max in the node params.",
            vec![],
            vec![output("value", Float, f(0.0))],
        ),
        spec(
            "input.int_slider",
            "Int Slider",
            Input,
            true,
            "Pure integer parameter. Configure value/min/max in the node params.",
            vec![],
            vec![output("value", Int, i(0))],
        ),
        spec(
            "input.bool_toggle",
            "Bool Toggle",
            Input,
            true,
            "Pure boolean parameter. Configure value in the node params.",
            vec![],
            vec![output("value", Bool, b(false))],
        ),
        spec(
            "input.vec3",
            "Vec3 Input",
            Input,
            true,
            "Pure node combining three float inputs into a Vec3.",
            vec![
                input("x", Float, f(0.0)),
                input("y", Float, f(0.0)),
                input("z", Float, f(0.0)),
            ],
            vec![output("vec", Vec3, v(0.0, 0.0, 0.0))],
        ),
        spec(
            "input.plane",
            "Plane Input",
            Input,
            true,
            "Pure node building a construction plane from an origin and a normal.",
            vec![
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("normal", Vec3, v(0.0, 0.0, 1.0)),
            ],
            vec![output("plane", Plane, None)],
        ),
        // ---- Math (pure) ------------------------------------------------
        spec(
            "math.add",
            "Add",
            Math,
            true,
            "Pure node: a + b.",
            vec![input("a", Float, f(0.0)), input("b", Float, f(0.0))],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.sub",
            "Subtract",
            Math,
            true,
            "Pure node: a - b.",
            vec![input("a", Float, f(0.0)), input("b", Float, f(0.0))],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.mul",
            "Multiply",
            Math,
            true,
            "Pure node: a * b.",
            vec![input("a", Float, f(1.0)), input("b", Float, f(1.0))],
            vec![output("result", Float, f(1.0))],
        ),
        spec(
            "math.div",
            "Divide",
            Math,
            true,
            "Pure node: a / b (0 when b is 0).",
            vec![input("a", Float, f(0.0)), input("b", Float, f(1.0))],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.pow",
            "Pow",
            Math,
            true,
            "Pure node: base raised to the power exp.",
            vec![
                input("base", Float, f(2.0)),
                input("exp", Float, f(2.0)),
            ],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.lerp",
            "Lerp",
            Math,
            true,
            "Pure node linearly interpolating between a and b by t: a + (b - a) * t.",
            vec![
                input("a", Float, f(0.0)),
                input("b", Float, f(1.0)),
                input("t", Float, f(0.5)),
            ],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.clamp",
            "Clamp",
            Math,
            true,
            "Pure node clamping value into the [min, max] range.",
            vec![
                input("value", Float, f(0.5)),
                input("min", Float, f(0.0)),
                input("max", Float, f(1.0)),
            ],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.remap",
            "Remap",
            Math,
            true,
            "Pure node linearly remapping value from [in_min, in_max] to [out_min, out_max].",
            vec![
                input("value", Float, f(0.0)),
                input("in_min", Float, f(0.0)),
                input("in_max", Float, f(1.0)),
                input("out_min", Float, f(0.0)),
                input("out_max", Float, f(1.0)),
            ],
            vec![output("result", Float, f(0.0))],
        ),
        spec(
            "math.sin_cos",
            "Sin/Cos",
            Math,
            true,
            "Pure node computing sine and cosine of an angle given in degrees.",
            vec![input("angle_deg", Float, f(0.0))],
            vec![
                output("sin", Float, f(0.0)),
                output("cos", Float, f(1.0)),
            ],
        ),
        spec(
            "math.make_vec3",
            "Make Vec3",
            Math,
            true,
            "Pure node combining three float inputs into a Vec3.",
            vec![
                input("x", Float, f(0.0)),
                input("y", Float, f(0.0)),
                input("z", Float, f(0.0)),
            ],
            vec![output("vec", Vec3, v(0.0, 0.0, 0.0))],
        ),
        spec(
            "math.break_vec3",
            "Break Vec3",
            Math,
            true,
            "Pure node splitting a Vec3 into its x, y and z components.",
            vec![input("vec", Vec3, v(0.0, 0.0, 0.0))],
            vec![
                output("x", Float, f(0.0)),
                output("y", Float, f(0.0)),
                output("z", Float, f(0.0)),
            ],
        ),
        spec(
            "math.graph_mapper",
            "Graph Mapper",
            Math,
            true,
            "Pure node remapping a float list through a normalized graph. Values are normalized to 0..1 by their own min/max, then mapped by kind and returned in graph units: bezier (cubic graph from (0,0) to (1,1) with lower handle (p0,0) and upper handle (p1,1); p0 = p1 = 0.5 is the identity), gaussian (bell exp(-((t - p0)^2) / (2 p1^2))), sine (sin(pi (p1 t + p0))) or power ((1 - |p1|) t^p0 + |p1| t). Unknown kinds warn and leave the values unchanged.",
            vec![
                input("values", FloatList, empty_float_list()),
                input("kind", String, s("bezier")),
                input("p0", Float, f(0.5)),
                input("p1", Float, f(0.5)),
            ],
            vec![output("values", FloatList, empty_float_list())],
        ),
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
        // ---- Solid (pure) ----------------------------------------------
        spec(
            "solid.box",
            "Box",
            Solid,
            true,
            "Pure node creating a box solid centered at a point.",
            vec![
                input("width", Float, f(2.0)),
                input("depth", Float, f(2.0)),
                input("height", Float, f(2.0)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.chamfer_box",
            "Chamfer Box",
            Solid,
            true,
            "Pure node creating a watertight architectural chamfered box: 6 inset flat faces, 12 crisp 45-degree edge chamfers and 8 triangular corner chamfers. bevel is clamped to at most 45% of the smallest dimension.",
            vec![
                input("width", Float, f(2.0)),
                input("depth", Float, f(2.0)),
                input("height", Float, f(2.0)),
                input("bevel", Float, f(0.15)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.cylinder",
            "Cylinder",
            Solid,
            true,
            "Pure node creating a capped cylinder solid rising from a base point.",
            vec![
                input("radius", Float, f(1.0)),
                input("height", Float, f(2.0)),
                input("segments", Int, i(32)),
                input("base", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.sphere",
            "Sphere",
            Solid,
            true,
            "Pure node creating a UV sphere solid at a center.",
            vec![
                input("radius", Float, f(1.0)),
                input("segments", Int, i(24)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.cone",
            "Cone",
            Solid,
            true,
            "Pure node creating a capped cone solid rising from a base point to an apex.",
            vec![
                input("radius", Float, f(4.0)),
                input("height", Float, f(10.0)),
                input("segments", Int, i(24)),
                input("base", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.torus",
            "Torus",
            Solid,
            true,
            "Pure node creating a torus solid around the Z axis through a center point.",
            vec![
                input("major_radius", Float, f(6.0)),
                input("minor_radius", Float, f(1.8)),
                input("u_segments", Int, i(28)),
                input("v_segments", Int, i(16)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.plane",
            "Plane",
            Solid,
            true,
            "Pure node creating a clean rectangular planar surface in the XY plane at a center.",
            vec![
                input("width", Float, f(20.0)),
                input("depth", Float, f(20.0)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.extrude",
            "Extrude",
            Solid,
            true,
            "Pure node extruding a curve along a direction vector into a solid.",
            vec![
                input("curve", Curve, empty_curve()),
                input("direction", Vec3, v(0.0, 0.0, 1.0)),
                input("cap", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.revolve",
            "Revolve",
            Solid,
            true,
            "Pure node revolving a curve around the Z axis into a solid.",
            vec![
                input("curve", Curve, empty_curve()),
                input("angle_deg", Float, f(360.0)),
                input("segments", Int, i(32)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.pipe",
            "Pipe",
            Solid,
            true,
            "Pure node sweeping a circular profile of the given radius along a curve.",
            vec![
                input("curve", Curve, empty_curve()),
                input("radius", Float, f(0.25)),
                input("segments", Int, i(12)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.loft_tower",
            "Loft Tower",
            Solid,
            true,
            "Pure node lofting rotated, tapered polygon floor outlines into a tower facade. Also outputs the floor outline curves.",
            vec![
                input("radius", Float, f(10.0)),
                input("sides", Int, i(6)),
                input("height", Float, f(48.0)),
                input("floors", Int, i(16)),
                input("twist_deg", Float, f(115.0)),
                input("taper", Float, f(0.65)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("curves", CurveList, None),
            ],
        ),
        spec(
            "solid.beam",
            "Beam",
            Solid,
            true,
            "Pure node creating a (possibly tapered) rectangular beam between start and end points.",
            vec![
                input("start", Vec3, v(0.0, 0.0, 0.0)),
                input("end", Vec3, v(0.0, 0.0, 5.0)),
                input("width", Float, f(0.4)),
                input("depth", Float, f(0.4)),
                input("end_width", Float, f(0.0)),
                input("end_depth", Float, f(0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.sweep_rect",
            "Sweep Rect",
            Solid,
            true,
            "Pure node sweeping a rectangular section along a curve.",
            vec![
                input("curve", Curve, empty_curve()),
                input("width", Float, f(0.4)),
                input("depth", Float, f(0.2)),
                input("up", Vec3, v(0.0, 0.0, 1.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.loft_sections",
            "Loft Sections",
            Solid,
            true,
            "Pure node lofting through up to four section curves (non-empty sections, at least two required).",
            vec![
                input("a", Curve, empty_curve()),
                input("b", Curve, empty_curve()),
                input("c", Curve, empty_curve()),
                input("d", Curve, empty_curve()),
                input("cap", Bool, b(true)),
                input("align_corners", Bool, b(false)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.boolean_union",
            "Boolean Union",
            Solid,
            true,
            "Pure node computing the BSP union of two solids (tomo_geom::csg_union), preserving a's color and PBR properties.",
            vec![
                input("a", Geometry, empty_geometry()),
                input("b", Geometry, empty_geometry()),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.boolean_difference",
            "Boolean Difference",
            Solid,
            true,
            "Pure node computing the BSP difference a - b of two solids (tomo_geom::csg_difference), preserving a's color and PBR properties.",
            vec![
                input("a", Geometry, empty_geometry()),
                input("b", Geometry, empty_geometry()),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.boolean_intersection",
            "Boolean Intersection",
            Solid,
            true,
            "Pure node computing the BSP intersection of two solids (tomo_geom::csg_intersection), preserving a's color and PBR properties.",
            vec![
                input("a", Geometry, empty_geometry()),
                input("b", Geometry, empty_geometry()),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.slice_plane",
            "Slice Plane",
            Solid,
            true,
            "Pure node splitting a solid by a plane into front and back halves (tomo_geom::split_mesh_by_plane), optionally capped on the cutting plane.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("normal", Vec3, v(0.0, 0.0, 1.0)),
                input("cap", Bool, b(true)),
            ],
            vec![
                output("front", Geometry, empty_geometry()),
                output("back", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "solid.fillet_edge",
            "Fillet Edge",
            Solid,
            true,
            "Pure node rounding every sharp manifold edge of a solid with a circular fillet of `radius`, split into `segments` strips (0 clamps to 1, values above 16 clamp to 16). Concave edges gain material; boundary, non-manifold and near-flat edges are untouched, and a non-positive radius returns the input unchanged.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("radius", Float, f(0.1)),
                input("segments", Int, i(3)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.chamfer_edge",
            "Chamfer Edge",
            Solid,
            true,
            "Pure node chamfering every sharp manifold edge of a solid: each adjacent face is trimmed by `distance` along the edge and bridged with a flat strip. A non-positive distance returns the input unchanged.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("distance", Float, f(0.1)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.shell",
            "Shell",
            Solid,
            true,
            "Pure node hollowing a solid to the given wall `thickness` (clamped to 49% of the smallest bounding-box dimension): outer surface, inward-offset inner surface with reversed winding, and rim walls stitching every open boundary. A non-positive thickness returns the input unchanged.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("thickness", Float, f(0.1)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.boolean_split",
            "Boolean Split",
            Solid,
            true,
            "Pure node splitting solid a by solid b into the part outside b and the part inside b (tomo_geom::boolean_split). The two pieces partition a, and both keep a's color and PBR properties.",
            vec![
                input("a", Geometry, empty_geometry()),
                input("b", Geometry, empty_geometry()),
            ],
            vec![
                output("outside", Geometry, empty_geometry()),
                output("inside", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "solid.ellipsoid",
            "Ellipsoid",
            Solid,
            true,
            "Pure node creating an exact NURBS ellipsoid (tomo_nurbs::nurbs_ellipsoid) at a centre with semi-axes rx/ry/rz, tessellated at u_steps x v_steps into a display mesh.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("rx", Float, f(1.0)),
                input("ry", Float, f(1.0)),
                input("rz", Float, f(1.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.tcone",
            "Truncated Cone",
            Solid,
            true,
            "Pure node creating an exact NURBS truncated cone / frustum (tomo_nurbs::nurbs_truncated_cone) rising from a base point with bottom and top radii and a height, tessellated at u_steps x v_steps into a display mesh.",
            vec![
                input("base", Vec3, v(0.0, 0.0, 0.0)),
                input("bottom_radius", Float, f(2.0)),
                input("top_radius", Float, f(1.0)),
                input("height", Float, f(4.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(8)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.pyramid",
            "Pyramid",
            Solid,
            true,
            "Pure node creating an exact NURBS regular pyramid / frustum (tomo_nurbs::nurbs_pyramid) from a base centre, side count, base radius, height and top radius (0 = apex), tessellated at u_steps x v_steps into a display mesh.",
            vec![
                input("base", Vec3, v(0.0, 0.0, 0.0)),
                input("sides", Int, i(4)),
                input("radius", Float, f(2.0)),
                input("height", Float, f(4.0)),
                input("top_radius", Float, f(0.0)),
                input("u_steps", Int, i(16)),
                input("v_steps", Int, i(8)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "solid.tube",
            "Tube",
            Solid,
            true,
            "Pure node creating an exact NURBS hollow cylinder / tube solid (tomo_nurbs::nurbs_tube) along +Z from a base point with outer/inner radii and a height, tessellated at u_steps x v_steps into a display mesh.",
            vec![
                input("base", Vec3, v(0.0, 0.0, 0.0)),
                input("outer_radius", Float, f(1.0)),
                input("inner_radius", Float, f(0.5)),
                input("height", Float, f(2.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(8)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
    ]
}

#[inline(never)]
fn exact_and_architectural_nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    use PinType::Curve;
    use PinType::*;

    vec![
        // ---- NURBS exact surfaces/solids (pure) -------------------------
        spec(
            "nurbs.cylinder",
            "NURBS Cylinder",
            Solid,
            true,
            "Pure node creating an exact rational NURBS cylinder solid (BrepSolid::cylinder) rising from a base point, tessellated at u_steps x v_steps and emitting the exact B-Rep alongside.",
            vec![
                input("base", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(1.0)),
                input("height", Float, f(2.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(8)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.sphere",
            "NURBS Sphere",
            Solid,
            true,
            "Pure node creating an exact rational NURBS sphere solid (BrepSolid::sphere) at a center, tessellated at u_steps x v_steps and emitting the exact B-Rep alongside.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("radius", Float, f(1.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.torus",
            "NURBS Torus",
            Solid,
            true,
            "Pure node creating an exact rational NURBS torus solid (BrepSolid::torus) around the Z axis through a center, tessellated at u_steps x v_steps and emitting the exact B-Rep alongside.",
            vec![
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("major_radius", Float, f(6.0)),
                input("minor_radius", Float, f(1.8)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.revolve",
            "NURBS Revolve",
            Solid,
            true,
            "Pure node lifting a curve to a NurbsCurve and revolving it about an arbitrary axis (NurbsSurface::revolve), tessellated at u_steps x v_steps and emitting the exact single-face B-Rep alongside.",
            vec![
                input("curve", Curve, empty_curve()),
                input("axis_origin", Vec3, v(0.0, 0.0, 0.0)),
                input("axis_dir", Vec3, v(0.0, 0.0, 1.0)),
                input("angle_deg", Float, f(360.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.loft",
            "NURBS Loft",
            Solid,
            true,
            "Native loft: tessellated mesh and single-face B-Rep. Explicit samples override steps. polyline4_v1 restricts inputs to four aligned horizontal convex closed polylines (translation and uniform scale only, up to 2:1) for Web mesh compatibility (linear U, smooth cubic V). For 129–144 corners set U samples to the corner count and V samples to 24.",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
                input("u_samples", Int, i(28)),
                input("v_samples", Int, i(20)),
                input("polyline4_v1", Bool, b(false)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.sweep1",
            "NURBS Sweep1",
            Solid,
            true,
            "Pure node lifting a rail and a profile curve to NurbsCurves and sweeping the profile along the rail (NurbsSurface::sweep1), tessellated at u_steps x v_steps and emitting the exact single-face B-Rep alongside.",
            vec![
                input("rail", Curve, empty_curve()),
                input("profile", Curve, empty_curve()),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.extrude",
            "NURBS Extrude",
            Solid,
            true,
            "Pure node extruding a planar profile curve along a direction into an exact capped B-Rep prism (BrepSolid::extrude_capped), tessellated at u_steps x v_steps.",
            vec![
                input("curve", Curve, empty_curve()),
                input("direction", Vec3, v(0.0, 0.0, 1.0)),
                input("u_steps", Int, i(24)),
                input("v_steps", Int, i(16)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("brep", Brep, None),
            ],
        ),
        spec(
            "nurbs.curve_high_degree",
            "NURBS High-Degree Curve",
            NodeCategory::Curve,
            true,
            "Pure node building an exact rational NURBS curve of degree 1..7 from JSON control points and optional per-point weights (NurbsCurve::from_weighted_points), sampled back into a blueprint curve.",
            vec![
                input(
                    "points_json",
                    String,
                    s("[[0,0,0],[2,0,3],[5,0,4],[8,0,0]]"),
                ),
                input("weights_json", String, s("")),
                input("degree", Int, i(3)),
                input("closed", Bool, b(false)),
            ],
            vec![
                output("nurbs_curve", NurbsCurve, None),
                output("curve", Curve, empty_curve()),
            ],
        ),
        spec(
            "nurbs.crv_2view",
            "NURBS Curve 2 View",
            NodeCategory::Curve,
            true,
            "Pure node combining a plan (XY) curve with an elevation curve into a single 3D curve (nurbs_crv_2view), sampled back into a blueprint curve.",
            vec![
                input("plan_curve", Curve, empty_curve()),
                input("elev_curve", Curve, empty_curve()),
                input("samples", Int, i(48)),
            ],
            vec![
                output("nurbs_curve", NurbsCurve, None),
                output("curve", Curve, empty_curve()),
            ],
        ),
        spec(
            "nurbs.blend_curves",
            "NURBS Blend Curves",
            NodeCategory::Curve,
            true,
            "Pure node building a cubic (G1) or quintic (G2) blend from the end of c0 to the start of c1 (nurbs_blend_curves); bulge0/bulge1 scale the matched end tangents.",
            vec![
                input("c0", Curve, empty_curve()),
                input("c1", Curve, empty_curve()),
                input("g2", Bool, b(false)),
                input("bulge0", Float, f(1.0)),
                input("bulge1", Float, f(1.0)),
            ],
            vec![
                output("nurbs_curve", NurbsCurve, None),
                output("curve", Curve, empty_curve()),
            ],
        ),
        spec(
            "nurbs.rebuild_curve",
            "NURBS Rebuild Curve",
            NodeCategory::Curve,
            true,
            "Pure node rebuilding a curve at `degree` with `ctrl_count` control points by uniform arc-length resampling (nurbs_rebuild_curve), sampled back into a blueprint curve.",
            vec![
                input("curve", Curve, empty_curve()),
                input("degree", Int, i(3)),
                input("ctrl_count", Int, i(16)),
            ],
            vec![
                output("nurbs_curve", NurbsCurve, None),
                output("curve", Curve, empty_curve()),
            ],
        ),
        spec(
            "nurbs.perp_frames",
            "NURBS Perp Frames",
            NodeCategory::Curve,
            true,
            "Pure node sampling `count` rotation-minimizing perpendicular frames along a curve (nurbs_perp_frames): origins, unit tangents, normals and binormals.",
            vec![
                input("curve", Curve, empty_curve()),
                input("count", Int, i(16)),
            ],
            vec![
                output("points", Vec3List, empty_vec3_list()),
                output("tangents", Vec3List, empty_vec3_list()),
                output("normals", Vec3List, empty_vec3_list()),
                output("binormals", Vec3List, empty_vec3_list()),
            ],
        ),
        spec(
            "nurbs.sweep2",
            "NURBS Sweep2",
            Solid,
            true,
            "Pure node sweeping profile curves between two rails (NurbsSurface::sweep2), tessellated at u_samples x v_samples. thickness > 0 also builds an exact offset shell B-Rep.",
            vec![
                input("rail1", Curve, empty_curve()),
                input("rail2", Curve, empty_curve()),
                input("profiles", CurveList, empty_curve_list()),
                input("u_samples", Int, i(24)),
                input("v_samples", Int, i(16)),
                input("thickness", Float, f(0.0)),
            ],
            vec![
                output("surface", NurbsSurface, None),
                output("brep", Brep, None),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "nurbs.network_srf",
            "NURBS Network Surface",
            Solid,
            true,
            "Pure node building a network surface through crossing u/v curve networks (NurbsSurface::network_srf), tessellated at u_samples x v_samples. thickness > 0 also builds an exact offset shell B-Rep.",
            vec![
                input("u_curves", CurveList, empty_curve_list()),
                input("v_curves", CurveList, empty_curve_list()),
                input("u_samples", Int, i(24)),
                input("v_samples", Int, i(16)),
                input("thickness", Float, f(0.0)),
            ],
            vec![
                output("surface", NurbsSurface, None),
                output("brep", Brep, None),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "nurbs.blend_srf",
            "NURBS Blend Surface",
            Solid,
            true,
            "Pure node blending two faces along matching edges (NurbsSurface::blend_srf): edges index 0=u_min, 1=u_max, 2=v_min, 3=v_max; g2 builds a quintic G2 ribbon. thickness > 0 also builds an exact offset shell B-Rep.",
            vec![
                input("srf_a", Brep, None),
                input("srf_b", Brep, None),
                input("edge_a", Int, i(1)),
                input("edge_b", Int, i(0)),
                input("bulge", Float, f(1.0)),
                input("g2", Bool, b(false)),
                input("u_samples", Int, i(24)),
                input("v_samples", Int, i(16)),
                input("thickness", Float, f(0.0)),
            ],
            vec![
                output("surface", NurbsSurface, None),
                output("brep", Brep, None),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "nurbs.planar_trimmed",
            "NURBS Planar Trimmed",
            Solid,
            true,
            "Pure node building an exact planar trimmed B-Rep face from an outer boundary curve plus hole curves (BrepFace::planar_trimmed); thickness > 0 turns it into an exact offset shell.",
            vec![
                input("outer_curve", Curve, empty_curve()),
                input("holes", CurveList, empty_curve_list()),
                input("thickness", Float, f(0.0)),
                input("u_samples", Int, i(24)),
                input("v_samples", Int, i(24)),
            ],
            vec![
                output("brep", Brep, None),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "nurbs.trim_srf",
            "NURBS Trim Surface",
            Solid,
            true,
            "Pure node trimming an existing B-Rep face by pulling an outer boundary curve and hole curves onto its surface (BrepFace::trimmed); thickness > 0 turns it into an exact offset shell.",
            vec![
                input("surface", Brep, None),
                input("outer_curve", Curve, empty_curve()),
                input("holes", CurveList, empty_curve_list()),
                input("thickness", Float, f(0.0)),
                input("u_samples", Int, i(24)),
                input("v_samples", Int, i(24)),
            ],
            vec![
                output("brep", Brep, None),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "nurbs.project_curve",
            "NURBS Project Curve",
            NodeCategory::Curve,
            true,
            "Pure node pulling a curve onto a B-Rep face's surface (project_curve_to_surface_uv), emitting the on-surface NURBS curve and its sampled blueprint curve.",
            vec![
                input("curve", Curve, empty_curve()),
                input("surface", Brep, None),
                input("samples", Int, i(48)),
            ],
            vec![
                output("nurbs_curve", NurbsCurve, None),
                output("curve", Curve, empty_curve()),
            ],
        ),
        spec(
            "nurbs.offset_shell",
            "NURBS Offset Shell",
            Solid,
            true,
            "Pure node offsetting a trimmed B-Rep face by `thickness` into a closed exact shell (BrepSolid::offset_trimmed_shell), tessellated at u_samples x v_samples.",
            vec![
                input("brep", Brep, None),
                input("thickness", Float, f(0.5)),
                input("u_samples", Int, i(24)),
                input("v_samples", Int, i(24)),
            ],
            vec![
                output("brep", Brep, None),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "nurbs.fillet_corner",
            "NURBS Fillet Corner",
            NodeCategory::Curve,
            true,
            "Pure node filleting the corner at `corner` between segments to `p0` and `p1` with an exact rational quadratic NURBS arc (tomo_nurbs::nurbs_fillet_corner); emits a warning and an empty curve when the corner cannot be filleted at the given radius.",
            vec![
                input("p0", Vec3, v(4.0, 0.0, 0.0)),
                input("corner", Vec3, v(0.0, 0.0, 0.0)),
                input("p1", Vec3, v(0.0, 4.0, 0.0)),
                input("radius", Float, f(1.0)),
                input("samples", Int, i(24)),
            ],
            vec![
                output("curve", Curve, empty_curve()),
                output("t0", Vec3, v(0.0, 0.0, 0.0)),
                output("t1", Vec3, v(0.0, 0.0, 0.0)),
            ],
        ),
        spec(
            "nurbs.offset_curve",
            "NURBS Offset Curve",
            NodeCategory::Curve,
            true,
            "Pure node offsetting a curve in its XY plane by `distance` along the left-hand tangent normal (tomo_nurbs::nurbs_offset_planar_curve), sampled back into a blueprint curve.",
            vec![
                input("curve", Curve, empty_curve()),
                input("distance", Float, f(0.5)),
                input("samples", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "nurbs.iso_curve",
            "NURBS Iso Curve",
            NodeCategory::Curve,
            true,
            "Pure node extracting an isoparametric curve from the grid surface built over a curve list (tomo_nurbs::nurbs_surface_iso_curve): along u at fixed v, or along v at fixed u.",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("along_u", Bool, b(true)),
                input("param", Float, f(0.5)),
                input("samples", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.project_to_srf",
            "Project Curve to Surface",
            NodeCategory::Curve,
            true,
            "Pure node projecting a curve onto a surface along a direction (tomo_nurbs::nurbs_project_curve_to_surface): each curve sample casts a ray and contiguous surface hits become curves. Accepts an exact NURBS surface or a planar/box display mesh (its dominant plane is used).",
            vec![
                input("curve", Curve, empty_curve()),
                input("geometry", Geometry, empty_geometry()),
                input("direction", Vec3, v(0.0, 0.0, -1.0)),
                input("samples", Int, i(32)),
            ],
            vec![output("curves", CurveList, empty_curve_list())],
        ),
        spec(
            "curve.pull_to_srf",
            "Pull Curve to Surface",
            NodeCategory::Curve,
            true,
            "Pure node pulling a curve onto a surface by closest point (tomo_nurbs::nurbs_pull_curve_to_surface), interpolating the on-surface samples into a NURBS curve. Accepts an exact NURBS surface or a planar/box display mesh (its dominant plane is used).",
            vec![
                input("curve", Curve, empty_curve()),
                input("geometry", Geometry, empty_geometry()),
                input("samples", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "curve.extract_isocurve",
            "Extract Iso Curve",
            NodeCategory::Curve,
            true,
            "Pure node extracting an exact isoparametric curve from a surface (tomo_nurbs::nurbs_extract_isocurve): u = param when is_u is true, else v = param. Accepts an exact NURBS surface or a planar/box display mesh (its dominant plane is used).",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("is_u", Bool, b(true)),
                input("param", Float, f(0.5)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "nurbs.curvature_sample",
            "NURBS Curvature Sample",
            NodeCategory::Math,
            true,
            "Pure node sampling point, unit normal, Gaussian curvature and mean curvature of the grid surface built over a curve list at (u, v) (tomo_nurbs::nurbs_surface_curvature).",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u", Float, f(0.5)),
                input("v", Float, f(0.5)),
            ],
            vec![
                output("point", Vec3, v(0.0, 0.0, 0.0)),
                output("normal", Vec3, v(0.0, 0.0, 1.0)),
                output("gaussian", Float, f(0.0)),
                output("mean", Float, f(0.0)),
            ],
        ),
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
            "Pure node panelizing a B-Rep face (or NurbsSurface) into a diamond diagrid of exact NURBS struts and glass panes clipped to the face's UV trim loops (tomo_nurbs::panelize_diagrid_brep); emits the exact frame/glass solids alongside their meshes.",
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
        // ---- Architectural primitives (pure) -----------------------------
        spec(
            "arch.box_frame",
            "Arch Box Frame",
            Solid,
            true,
            "Pure node creating a recessed structural bay / loggia box frame (tomo_geom::make_box_frame) centered at an origin with its base at origin.z.",
            vec![
                input("width", Float, f(3.6)),
                input("depth", Float, f(2.0)),
                input("height", Float, f(3.0)),
                input("wall_t", Float, f(0.25)),
                input("slab_t", Float, f(0.25)),
                input("back_wall", Bool, b(true)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.window_bay",
            "Arch Window Bay",
            Solid,
            true,
            "Pure node creating a recessed curtain-wall window bay (tomo_geom::make_window_bay) with perimeter frame, mullions, transoms and recessed glass.",
            vec![
                input("width", Float, f(3.0)),
                input("height", Float, f(3.2)),
                input("recess_depth", Float, f(0.45)),
                input("frame_w", Float, f(0.12)),
                input("cols", Int, i(3)),
                input("rows", Int, i(2)),
                input("mullion_w", Float, f(0.06)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![
                output("frame", Geometry, empty_geometry()),
                output("glass", Geometry, empty_geometry()),
            ],
        ),
        spec(
            "arch.fluted_pier",
            "Arch Fluted Pier",
            Solid,
            true,
            "Pure node creating a deeply fluted curved facade pier (tomo_geom::make_fluted_pier) extruded from origin.z.",
            vec![
                input("width", Float, f(0.85)),
                input("depth", Float, f(0.65)),
                input("height", Float, f(3.8)),
                input("flute_depth", Float, f(0.22)),
                input("segments", Int, i(12)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.tapered_piloti",
            "Arch Tapered Piloti",
            Solid,
            true,
            "Pure node creating a sculpted tapered piloti frustum (tomo_geom::make_tapered_piloti) between bottom and top rectangles.",
            vec![
                input("bottom_w", Float, f(0.9)),
                input("bottom_d", Float, f(1.2)),
                input("top_w", Float, f(1.6)),
                input("top_d", Float, f(2.2)),
                input("height", Float, f(7.0)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.wall_openings",
            "Arch Wall Openings",
            Solid,
            true,
            "Pure node creating a wall with rectangular door/window cutouts (tomo_geom::make_wall_with_openings). openings_csv is semicolon-separated x,z,w,h tuples; empty means a solid wall.",
            vec![
                input("length", Float, f(10.0)),
                input("thickness", Float, f(0.3)),
                input("height", Float, f(3.2)),
                input(
                    "openings_csv",
                    String,
                    s("1.5,0.9,2.0,1.5;5.5,0.0,1.2,2.2"),
                ),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.stair_flight",
            "Arch Stair Flight",
            Solid,
            true,
            "Pure node creating a solid stepped stair flight rising along +Y and +Z (tomo_geom::make_stair_flight) from an origin.",
            vec![
                input("width", Float, f(2.4)),
                input("rise", Float, f(0.17)),
                input("run", Float, f(0.30)),
                input("steps", Int, i(16)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.extrude_profile",
            "Arch Extrude Profile",
            Solid,
            true,
            "Pure node extruding a Vec3 list profile (projected to XY) along +Z (tomo_geom::make_extruded_profile).",
            vec![
                input("points", Vec3List, empty_vec3_list()),
                input("height", Float, f(3.0)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.level_stack",
            "Arch Level Stack",
            Solid,
            true,
            "Pure node replicating a geometry translated by (0, 0, z) at each comma-separated elevation in levels_csv. Outputs the merged geometry (when merge is true) and the per-level geometry list.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("levels_csv", String, s("0,4.0,8.0,12.0")),
                input("merge", Bool, b(true)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("list", GeometryList, empty_geometry_list()),
            ],
        ),
        spec(
            "arch.sweep_profile",
            "Arch Sweep Profile",
            Solid,
            true,
            "Pure node sweeping a 2D profile (profile_xy_json, a JSON array of [x,y] points) along a path (tomo_geom::sweep_profile_along_path). Uses the wired path curve when connected, otherwise path_points_json (a JSON array of [x,y,z] points). closed_path wraps the path into a loop.",
            vec![
                input(
                    "profile_xy_json",
                    String,
                    s("[[0,0],[0.35,0],[0.35,0.6],[0,0.6]]"),
                ),
                input("path", Curve, empty_curve()),
                input(
                    "path_points_json",
                    String,
                    s("[[0,0,0],[10,0,0],[10,8,0],[0,8,0]]"),
                ),
                input("closed_path", Bool, b(false)),
                input("up", Vec3, v(0.0, 0.0, 1.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "arch.glass_curtain",
            "Arch Glass Curtain",
            Solid,
            true,
            "Pure node building a glass curtain wall on a lofted surface from a curve list (surface_from_grid / loft, then panelize_quad_grid): metallic frames plus translucent glass panes with PBR materials.",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("u_divs", Int, i(8)),
                input("v_divs", Int, i(4)),
                input("mullion_w", Float, f(0.08)),
                input("mullion_d", Float, f(0.15)),
                input("glass_opacity", Float, f(0.42)),
                input("glass_r", Float, f(148.0)),
                input("glass_g", Float, f(198.0)),
                input("glass_b", Float, f(228.0)),
                input("frame_r", Float, f(52.0)),
                input("frame_g", Float, f(58.0)),
                input("frame_b", Float, f(66.0)),
            ],
            vec![
                output("frames", Geometry, empty_geometry()),
                output("glass", Geometry, empty_geometry()),
            ],
        ),
    ]
}

#[inline(never)]
fn edit_and_output_nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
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
        // ---- Transform (pure) ------------------------------------------
        spec(
            "transform.move",
            "Move",
            Transform,
            true,
            "Pure node translating a geometry by an offset vector.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("offset", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.rotate_z",
            "Rotate Z",
            Transform,
            true,
            "Pure node rotating a geometry around Z through a center point.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("angle_deg", Float, f(0.0)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.rotate_axis",
            "Rotate Axis",
            Transform,
            true,
            "Pure node rotating a geometry around an arbitrary axis through an origin.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("axis", Vec3, v(0.0, 0.0, 1.0)),
                input("angle_deg", Float, f(90.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.scale",
            "Scale",
            Transform,
            true,
            "Pure node scaling a geometry by a per-axis factor around a center point.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("factor", Vec3, v(1.0, 1.0, 1.0)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.scale_xyz",
            "Scale XYZ",
            Transform,
            true,
            "Pure node non-uniformly scaling a geometry by sx/sy/sz around a center point, flipping triangle winding when sx*sy*sz < 0 and recomputing outward normals.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("sx", Float, f(1.0)),
                input("sy", Float, f(1.0)),
                input("sz", Float, f(1.0)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.twist",
            "Twist",
            Transform,
            true,
            "Pure node twisting a geometry progressively along its height.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("angle_deg", Float, f(0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.bend",
            "Bend",
            Transform,
            true,
            "Pure node bending a geometry into a circular arc in the XY plane (tomo_geom::bend_mesh): the bend runs along +X from the bounding-box minimum, the neutral axis is the bounding-box centre line in Y, and angle_deg is spread over the X length. Errors when the radius would fold the mesh.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("angle_deg", Float, f(90.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.taper",
            "Taper",
            Transform,
            true,
            "Pure node tapering a geometry linearly along Z (tomo_geom::taper_mesh): the bounding-box bottom keeps its XY size while the top is scaled by top_scale about the vertical axis through the bounding-box centre.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("top_scale", Float, f(0.5)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.stretch",
            "Stretch",
            Transform,
            true,
            "Pure node stretching a geometry along an axis by factor, anchored at origin (tomo_geom::stretch_mesh): points on the plane through origin normal to axis stay fixed and points further along the axis move proportionally further.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("factor", Float, f(2.0)),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("axis", Vec3, v(0.0, 0.0, 1.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.shear",
            "Shear",
            Transform,
            true,
            "Pure node shearing a geometry so X and Y offsets grow linearly with height above the bounding-box bottom (tomo_geom::shear_mesh): x' = x + shear_x*(z - z_min), y' = y + shear_y*(z - z_min); the base layer stays fixed and Z is unchanged.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("shear_x", Float, f(0.5)),
                input("shear_y", Float, f(0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.cage_edit",
            "Cage Edit",
            Transform,
            true,
            "Pure node deforming a geometry with a free-form (FFD) Bernstein lattice (tomo_geom::cage_edit_ffd): the lattice spans origin to origin + size with per-axis polynomial degrees degree_x/y/z, and displacements holds (dx+1)(dy+1)(dz+1) control offsets in X-major order (index = i + (dx+1)(j + (dy+1)k)). An empty displacement list is the identity; vertices outside the lattice are unchanged.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("origin", Vec3, v(-1.0, -1.0, -1.0)),
                input("size", Vec3, v(2.0, 2.0, 2.0)),
                input("degree_x", Int, i(1)),
                input("degree_y", Int, i(1)),
                input("degree_z", Int, i(1)),
                input("displacements", Vec3List, empty_vec3_list()),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.linear_array",
            "Linear Array",
            Transform,
            true,
            "Pure node repeating a geometry along a step vector.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("count", Int, i(3)),
                input("step", Vec3, v(3.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.polar_array",
            "Polar Array",
            Transform,
            true,
            "Pure node repeating a geometry around Z through a center point.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("count", Int, i(8)),
                input("center", Vec3, v(0.0, 0.0, 0.0)),
                input("total_angle_deg", Float, f(360.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.mirror",
            "Mirror",
            Transform,
            true,
            "Pure node mirroring a geometry across a plane through an origin with a normal.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("normal", Vec3, v(1.0, 0.0, 0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.merge",
            "Merge",
            Transform,
            true,
            "Pure node merging two geometries into one.",
            vec![
                input("a", Geometry, empty_geometry()),
                input("b", Geometry, empty_geometry()),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "material.pbr",
            "Material PBR",
            Transform,
            true,
            "Pure node tagging a geometry with a PBR material: applies RGB only when r, g and b are all >= 0 (negative defaults keep the source color), plus opacity/roughness/metalness (clamped by TriMesh::with_pbr) and an optional name.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("r", Float, f(-1.0)),
                input("g", Float, f(-1.0)),
                input("b", Float, f(-1.0)),
                input("opacity", Float, f(1.0)),
                input("roughness", Float, f(0.55)),
                input("metalness", Float, f(0.0)),
                input("name", String, s("")),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.set_color",
            "Set Color",
            Transform,
            true,
            "Pure node tagging a geometry with an RGB color (clamped to 0..=255) and, when non-empty, a new name. A GeometryList input is merged gracefully.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("r", Float, f(220.0)),
                input("g", Float, f(220.0)),
                input("b", Float, f(225.0)),
                input("name", String, s("")),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "transform.color_pattern",
            "Color Pattern",
            Transform,
            true,
            "Pure node cycling a semicolon-separated r,g,b palette over a geometry list: mesh idx gets palette[(idx / stride.max(1)) % palette.len()].",
            vec![
                input("list", GeometryList, empty_geometry_list()),
                input(
                    "palette_csv",
                    String,
                    s("204,62,52;226,182,52;46,98,168;58,138,88"),
                ),
                input("stride", Int, i(1)),
            ],
            vec![output("list", GeometryList, empty_geometry_list())],
        ),
        spec(
            "transform.orient",
            "Orient",
            Transform,
            true,
            "Pure node orienting a geometry for a facade: rotate around X by tilt_deg, then around Z by facing_deg, then translate by origin.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("origin", Vec3, v(0.0, 0.0, 0.0)),
                input("facing_deg", Float, f(0.0)),
                input("tilt_deg", Float, f(0.0)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "block.instance_array",
            "Block Instance Array",
            Transform,
            true,
            "Pure node placing scaled, Z-rotated, translated copies of a geometry from transforms_json: each entry is [x,y,z], [x,y,z,rot_z_deg], or an object {pos:[x,y,z], rot_z:deg, scale:[sx,sy,sz]}. Copies are merged into one geometry preserving the source color, name and PBR properties.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input(
                    "transforms_json",
                    String,
                    s("[[0,0,0,0],[5,0,0,0]]"),
                ),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        // ---- List (pure) ------------------------------------------------
        spec(
            "list.range",
            "List Range",
            List,
            true,
            "Pure node generating `count` evenly spaced floats from start to end, inclusive: values[i] = start + (end - start) * i / (count - 1). With count_is_steps, an integer number of steps adds one endpoint sample.",
            vec![
                input("start", Float, f(0.0)),
                input("end", Float, f(10.0)),
                input("count", Int, i(5)),
                input("count_is_steps", Bool, b(false)),
            ],
            vec![output("values", FloatList, empty_float_list())],
        ),
        spec(
            "list.series",
            "List Series",
            List,
            true,
            "Pure node generating `count` floats by arithmetic progression: values[i] = start + step * i.",
            vec![
                input("start", Float, f(0.0)),
                input("step", Float, f(1.0)),
                input("count", Int, i(5)),
            ],
            vec![output("values", FloatList, empty_float_list())],
        ),
        spec(
            "list.length",
            "List Length",
            List,
            true,
            "Pure node returning the number of elements in a float list.",
            vec![input("values", FloatList, empty_float_list())],
            vec![output("count", Int, i(0))],
        ),
        spec(
            "list.get_float",
            "List Get Float",
            List,
            true,
            "Pure node getting one float by index (negative indices count back from the end; out-of-range indices clamp to the nearest element).",
            vec![
                input("values", FloatList, empty_float_list()),
                input("index", Int, i(0)),
            ],
            vec![output("value", Float, f(0.0))],
        ),
        spec(
            "list.remap",
            "List Remap",
            List,
            true,
            "Pure node linearly remapping every element from [in_min, in_max] to [out_min, out_max].",
            vec![
                input("values", FloatList, empty_float_list()),
                input("in_min", Float, f(0.0)),
                input("in_max", Float, f(1.0)),
                input("out_min", Float, f(0.0)),
                input("out_max", Float, f(1.0)),
            ],
            vec![output("values", FloatList, empty_float_list())],
        ),
        spec(
            "list.eval_expr",
            "List Eval Expr",
            List,
            true,
            "Pure node evaluating a safe parametric expression per element. Variables: t/x (the element value), i (its index), n (list length), pi, e. Operators: + - * / % ^ (power, right-associative), parentheses, implicit multiplication (2t). Functions: sin cos tan asin acos atan atan2 abs sqrt exp ln log log10 floor ceil round sign pow min max clamp lerp. Unparseable expressions leave the list unchanged.",
            vec![
                input("values", FloatList, empty_float_list()),
                input("expr", String, s("t")),
            ],
            vec![output("values", FloatList, empty_float_list())],
        ),
        spec(
            "list.make_vec3",
            "List Make Vec3",
            List,
            true,
            "Pure node zipping xs/ys/zs float lists into a Vec3 list. The result length is the longest input; a singleton broadcasts, a shorter non-empty list repeats its last element, and an empty list reads as zero.",
            vec![
                input("xs", FloatList, empty_float_list()),
                input("ys", FloatList, empty_float_list()),
                input("zs", FloatList, empty_float_list()),
            ],
            vec![output("points", Vec3List, empty_vec3_list())],
        ),
        spec(
            "list.curve_divide",
            "List Curve Divide",
            List,
            true,
            "Pure node dividing a curve into `count` arc-length-spaced points, with normalized parameters alongside.",
            vec![
                input("curve", Curve, empty_curve()),
                input("count", Int, i(10)),
            ],
            vec![
                output("points", Vec3List, empty_vec3_list()),
                output("params", FloatList, empty_float_list()),
            ],
        ),
        spec(
            "list.beams_between",
            "List Beams Between",
            List,
            true,
            "Pure node building one rectangular beam per (starts[i], ends[i]) pair into a single merged geometry. A singleton list broadcasts against a longer one.",
            vec![
                input("starts", Vec3List, empty_vec3_list()),
                input("ends", Vec3List, empty_vec3_list()),
                input("width", Float, f(0.2)),
                input("depth", Float, f(0.2)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "list.copy_to_points",
            "List Copy To Points",
            List,
            true,
            "Pure node placing a translated copy of a geometry at every point of a Vec3 list, merged into one geometry.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("points", Vec3List, empty_vec3_list()),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "list.loft_curve_list",
            "List Loft Curve List",
            List,
            true,
            "Pure node lofting through every curve of a CurveList (e.g. the floor outlines of solid.loft_tower).",
            vec![
                input("curves", CurveList, empty_curve_list()),
                input("cap", Bool, b(true)),
            ],
            vec![output("geometry", Geometry, empty_geometry())],
        ),
        spec(
            "list.polyline_from_points",
            "List Polyline From Points",
            List,
            true,
            "Pure node building a polyline curve through a Vec3 list.",
            vec![
                input("points", Vec3List, empty_vec3_list()),
                input("closed", Bool, b(false)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "list.nurbs_from_points",
            "List Nurbs From Points",
            List,
            true,
            "Pure node building a smooth cubic NURBS curve through a Vec3 list of control points.",
            vec![
                input("points", Vec3List, empty_vec3_list()),
                input("closed", Bool, b(false)),
                input("samples", Int, i(32)),
            ],
            vec![output("curve", Curve, empty_curve())],
        ),
        spec(
            "list.array_2d",
            "List Array 2D",
            List,
            true,
            "Pure node replicating a geometry over a count_x by count_y grid with translation (ix*step_x, iy*step_y, iy*step_z), so step_y builds a plan grid and step_z stacks facade floors. merge=true also outputs one merged geometry preserving color and name.",
            vec![
                input("geometry", Geometry, empty_geometry()),
                input("count_x", Int, i(4)),
                input("count_y", Int, i(3)),
                input("step_x", Float, f(3.6)),
                input("step_y", Float, f(0.0)),
                input("step_z", Float, f(3.2)),
                input("merge", Bool, b(true)),
            ],
            vec![
                output("geometry", Geometry, empty_geometry()),
                output("list", GeometryList, empty_geometry_list()),
            ],
        ),
        spec(
            "list.collect_curves",
            "List Collect Curves",
            List,
            true,
            "Pure node concatenating list_a and list_b plus every wired non-empty curve in c0..c11, in order, into one CurveList. Ideal for feeding arbitrary cross-sections into nurbs.loft and panel.* nodes.",
            vec![
                input("list_a", CurveList, empty_curve_list()),
                input("list_b", CurveList, empty_curve_list()),
                input("c0", Curve, empty_curve()),
                input("c1", Curve, empty_curve()),
                input("c2", Curve, empty_curve()),
                input("c3", Curve, empty_curve()),
                input("c4", Curve, empty_curve()),
                input("c5", Curve, empty_curve()),
                input("c6", Curve, empty_curve()),
                input("c7", Curve, empty_curve()),
                input("c8", Curve, empty_curve()),
                input("c9", Curve, empty_curve()),
                input("c10", Curve, empty_curve()),
                input("c11", Curve, empty_curve()),
            ],
            vec![
                output("curves", CurveList, empty_curve_list()),
                output("count", Int, i(0)),
            ],
        ),
        spec(
            "list.collect_curves_dynamic",
            "List Collect Curves Dynamic",
            List,
            true,
            "Pure node concatenating list_a and list_b plus every wired non-empty curve in c0..c7, in order, into one CurveList. A leaner list.collect_curves with eight extra single-curve pins for smaller panels.",
            vec![
                input("list_a", CurveList, empty_curve_list()),
                input("list_b", CurveList, empty_curve_list()),
                input("c0", Curve, empty_curve()),
                input("c1", Curve, empty_curve()),
                input("c2", Curve, empty_curve()),
                input("c3", Curve, empty_curve()),
                input("c4", Curve, empty_curve()),
                input("c5", Curve, empty_curve()),
                input("c6", Curve, empty_curve()),
                input("c7", Curve, empty_curve()),
            ],
            vec![output("curves", CurveList, empty_curve_list())],
        ),
        spec(
            "list.collect_geometry",
            "List Collect Geometry",
            List,
            true,
            "Pure node collecting list_a plus every wired non-empty geometry in g0..g7, in order. When merge is true it also outputs one merged geometry preserving the first non-default color and first non-empty name.",
            vec![
                input("list_a", GeometryList, empty_geometry_list()),
                input("g0", Geometry, empty_geometry()),
                input("g1", Geometry, empty_geometry()),
                input("g2", Geometry, empty_geometry()),
                input("g3", Geometry, empty_geometry()),
                input("g4", Geometry, empty_geometry()),
                input("g5", Geometry, empty_geometry()),
                input("g6", Geometry, empty_geometry()),
                input("g7", Geometry, empty_geometry()),
                input("merge", Bool, b(true)),
            ],
            vec![
                output("list", GeometryList, empty_geometry_list()),
                output("geometry", Geometry, empty_geometry()),
            ],
        ),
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

#[inline(never)]
fn research_nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    use PinType::Curve;
    use PinType::*;

    vec![
        // ---- Rhino V9 curve nodes (pure) --------------------------------
        spec("curve.catenary", "Catenary Curve", NodeCategory::Curve, true,
            "Pure node building a catenary curve between origin and end with the given arc length (tomo_nurbs::nurbs_catenary).",
            vec![input("origin", Vec3, v(0.0, 0.0, 0.0)), input("end", Vec3, v(10.0, 0.0, 0.0)), input("length", Float, f(12.0)), input("count", Int, i(32))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.parabola", "Parabola Curve", NodeCategory::Curve, true,
            "Pure node building a parabola from vertex origin and focus center, sampled across length (tomo_nurbs::nurbs_parabola).",
            vec![input("origin", Vec3, v(0.0, 0.0, 0.0)), input("center", Vec3, v(0.0, 0.0, 2.0)), input("length", Float, f(5.0)), input("count", Int, i(32))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.hyperbola", "Hyperbola Curve", NodeCategory::Curve, true,
            "Pure node building a hyperbola branch at center with semi-axis radius (a) and height (b), sampled across length (tomo_nurbs::nurbs_hyperbola).",
            vec![input("center", Vec3, v(0.0, 0.0, 0.0)), input("radius", Float, f(3.0)), input("height", Float, f(2.0)), input("length", Float, f(1.0)), input("count", Int, i(32))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.elmo_rebuild", "Elmo Rebuild Curve", NodeCategory::Curve, true,
            "Pure node rebuilding a curve with count control points at degree, smoothed by smooth (Elmo least-squares rebuild, tomo_nurbs::elmo_rebuild_curve).",
            vec![input("curve", Curve, empty_curve()), input("count", Int, i(16)), input("degree", Int, i(3)), input("smooth", Float, f(0.1))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.inflate", "Inflate Curve", NodeCategory::Curve, true,
            "Pure node inflating a planar curve outward by distance (tomo_nurbs::inflate_curve_2d).",
            vec![input("curve", Curve, empty_curve()), input("distance", Float, f(0.5))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.stretch", "Stretch Curve Length", NodeCategory::Curve, true,
            "Pure node stretching an open curve to the target length, moving the end when from_end is true (tomo_nurbs::stretch_curve).",
            vec![input("curve", Curve, empty_curve()), input("length", Float, f(12.0)), input("from_end", Bool, b(true))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.fillet_corners", "Fillet Curve Corners", NodeCategory::Curve, true,
            "Pure node filleting every interior corner of a curve at radius (tomo_nurbs::nurbs_fillet_corners).",
            vec![input("curve", Curve, empty_curve()), input("radius", Float, f(0.5))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.sub_curve", "Sub Curve", NodeCategory::Curve, true,
            "Pure node extracting the portion of a curve between domain fractions t0 and t1 (tomo_nurbs::nurbs_sub_crv).",
            vec![input("curve", Curve, empty_curve()), input("t0", Float, f(0.25)), input("t1", Float, f(0.75))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.offset_normal", "Offset Curve Normal", NodeCategory::Curve, true,
            "Pure node offsetting a curve by distance along its in-plane normal (tomo_nurbs::nurbs_offset_normal).",
            vec![input("curve", Curve, empty_curve()), input("distance", Float, f(0.5))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.gcon", "Curve GCon Continuity", NodeCategory::Curve, true,
            "Pure node measuring G0 gap, G1 angle (result, degrees) and curvature delta between the closest endpoints of curve_a and curve_b (tomo_nurbs::nurbs_gcon).",
            vec![input("curve_a", Curve, empty_curve()), input("curve_b", Curve, empty_curve())],
            vec![output("result", Float, f(0.0)), output("gap", Float, f(0.0)), output("curvature", Float, f(0.0))]),
        // ---- Rhino V9 solid/surface nodes (pure) ------------------------
        spec("solid.dev_loft", "Developable Loft", Solid, true,
            "Pure node lofting a developable surface through curve_a and curve_b (tomo_nurbs::nurbs_dev_loft), tessellated to geometry.",
            vec![input("curve_a", Curve, empty_curve()), input("curve_b", Curve, empty_curve()), input("count", Int, i(16))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.drape", "Drape Surface", Solid, true,
            "Pure node draping a count by count grid surface from height down onto a mesh (tomo_nurbs::nurbs_drape_surface), tessellated to geometry.",
            vec![input("geometry", Geometry, empty_geometry()), input("count", Int, i(12)), input("height", Float, f(10.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.paraboloid", "Paraboloid Solid", Solid, true,
            "Pure node building a closed paraboloid solid at origin with radius and height (tomo_nurbs::nurbs_paraboloid), tessellated to geometry.",
            vec![input("origin", Vec3, v(0.0, 0.0, 0.0)), input("radius", Float, f(3.0)), input("height", Float, f(4.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.truncated_pyramid", "Truncated Pyramid", Solid, true,
            "Pure node building a regular truncated pyramid at origin: bottom radius, height, sides from count, top radius from distance (tomo_nurbs::nurbs_truncated_pyramid), tessellated to geometry.",
            vec![input("origin", Vec3, v(0.0, 0.0, 0.0)), input("radius", Float, f(3.0)), input("height", Float, f(4.0)), input("count", Int, i(4)), input("distance", Float, f(1.5))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.ribbon", "Ribbon Surface", Solid, true,
            "Pure node building a ribbon surface by sweeping a curve along origin (the ribbon direction) by distance (tomo_nurbs::nurbs_ribbon_offset), tessellated to geometry.",
            vec![input("curve", Curve, empty_curve()), input("distance", Float, f(1.5)), input("origin", Vec3, v(0.0, 1.0, 0.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.tween_surfaces", "Tween Surfaces", Solid, true,
            "Pure node tweening count intermediate surfaces between the surfaces built from curve_a and curve_b (tomo_nurbs::nurbs_tween_surfaces), merged and tessellated to geometry.",
            vec![input("curve_a", Curve, empty_curve()), input("curve_b", Curve, empty_curve()), input("count", Int, i(3))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.variable_offset_srf", "Variable Offset Surface", Solid, true,
            "Pure node offsetting the surface built from curve by a distance varying linearly to height along u (tomo_nurbs::nurbs_variable_offset_srf), tessellated to geometry.",
            vec![input("curve", Curve, empty_curve()), input("distance", Float, f(0.2)), input("height", Float, f(0.6))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.extrude_srf", "Extrude Surface", Solid, true,
            "Pure node extruding the surface built from curve along direction into a closed solid (tomo_nurbs::nurbs_extrude_srf), tessellated to geometry.",
            vec![input("curve", Curve, empty_curve()), input("direction", Vec3, v(0.0, 0.0, 3.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        // ---- Rhino V9 SubD nodes (pure) ---------------------------------
        spec("subd.multipipe", "SubD MultiPipe", SubD, true,
            "Pure node building a SubD multipipe of radius along every polyline in curves, with count profile sides (tomo_subd::subd_multipipe), shown smooth.",
            vec![input("curves", CurveList, empty_curve_list()), input("radius", Float, f(0.3)), input("count", Int, i(8))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("subd.loft", "SubD Loft", SubD, true,
            "Pure node lofting a SubD cage through the profiles in curves; closed treats profiles as rings (tomo_subd::subd_loft), shown smooth.",
            vec![input("curves", CurveList, empty_curve_list()), input("closed", Bool, b(true))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("subd.sweep1", "SubD Sweep1", SubD, true,
            "Pure node sweeping profile along the rail curve (tomo_subd::subd_sweep1), shown smooth.",
            vec![input("curve", Curve, empty_curve()), input("profile", Curve, empty_curve())],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("subd.sweep2", "SubD Sweep2", SubD, true,
            "Pure node sweeping profile along curve guided by curve_a (tomo_subd::subd_sweep2), shown smooth.",
            vec![input("curve", Curve, empty_curve()), input("curve_a", Curve, empty_curve()), input("profile", Curve, empty_curve())],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("subd.radiate", "SubD Radiate", SubD, true,
            "Pure node radiating a SubD cage (from geometry when supplied, otherwise a unit box offset from center) into count copies about direction through center spanning angle degrees (tomo_subd::subd_radiate), shown smooth.",
            vec![input("geometry", Geometry, empty_geometry()), input("center", Vec3, v(0.0, 0.0, 0.0)), input("direction", Vec3, v(0.0, 0.0, 1.0)), input("count", Int, i(4)), input("angle", Float, f(360.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("subd.quad_remesh", "SubD Quad Remesh", SubD, true,
            "Pure node quad-remeshing a mesh to about count quads with level smoothing passes (tomo_subd::quad_remesh_trimesh), shown smooth.",
            vec![input("geometry", Geometry, empty_geometry()), input("count", Int, i(32)), input("level", Int, i(1))],
            vec![output("geometry", Geometry, empty_geometry())]),
        // ---- Rhino V8 / drafting / analysis nodes (pure) -----------------
        spec("solid.shrink_wrap", "Shrink Wrap Mesh", Solid, true,
            "Pure node shrink-wrapping a mesh at target edge length distance, offset radius, with count smoothing passes (tomo_geom::shrink_wrap_meshes).",
            vec![input("geometry", Geometry, empty_geometry()), input("distance", Float, f(0.5)), input("radius", Float, f(0.05)), input("count", Int, i(2))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("curve.make2d", "Make 2D Projection", NodeCategory::Curve, true,
            "Pure node projecting a mesh and curves into a 2D drafting drawing (view: Top/Front/Right/Perspective/FourView; closed includes hidden lines), returned as 2D curves at z=0 (tomo_geom::make_2d_projection).",
            vec![input("geometry", Geometry, empty_geometry()), input("curves", CurveList, empty_curve_list()), input("view", String, s("Top")), input("closed", Bool, b(true))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("curve.section", "Section Curves", NodeCategory::Curve, true,
            "Pure node intersecting a mesh with the plane through origin normal to direction, returned as ordered section curves (tomo_geom::section_meshes).",
            vec![input("geometry", Geometry, empty_geometry()), input("origin", Vec3, v(0.0, 0.0, 0.0)), input("direction", Vec3, v(0.0, 0.0, 1.0))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("curve.contour", "Contour Curves", NodeCategory::Curve, true,
            "Pure node cutting contour curves through a mesh at parallel planes through origin normal to direction every distance (tomo_geom::contour_meshes).",
            vec![input("geometry", Geometry, empty_geometry()), input("origin", Vec3, v(0.0, 0.0, 0.0)), input("direction", Vec3, v(0.0, 0.0, 1.0)), input("distance", Float, f(0.5))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("transform.maelstrom", "Maelstrom Twist", Transform, true,
            "Pure node twisting a mesh about the vertical axis through center by angle degrees, falling off to zero at radius (tomo_geom::maelstrom_mesh).",
            vec![input("geometry", Geometry, empty_geometry()), input("center", Vec3, v(0.0, 0.0, 0.0)), input("angle", Float, f(90.0)), input("radius", Float, f(5.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("transform.soft_move", "Soft Move Mesh", Transform, true,
            "Pure node softly moving a mesh by offset with smoothstep falloff from center to radius (tomo_geom::soft_move_mesh).",
            vec![input("geometry", Geometry, empty_geometry()), input("center", Vec3, v(0.0, 0.0, 0.0)), input("radius", Float, f(5.0)), input("offset", Vec3, v(0.0, 0.0, 1.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("math.clash_detect", "Clash Detect", Math, true,
            "Pure node detecting whether geometry and mesh clash (surfaces intersect or one lies inside the other), reported on the clashes pin (tomo_geom::clash_detect_meshes).",
            vec![input("geometry", Geometry, empty_geometry()), input("mesh", Geometry, empty_geometry())],
            vec![output("clashes", Bool, b(false)), output("result", Bool, b(false))]),
        spec("math.hydrostatics", "Hydrostatics Report", Math, true,
            "Pure node reporting displaced volume below waterline height and its centroid for a mesh (tomo_geom::hydrostatics_report).",
            vec![input("geometry", Geometry, empty_geometry()), input("height", Float, f(0.0))],
            vec![output("volume", Float, f(0.0)), output("centroid", Vec3, v(0.0, 0.0, 0.0))]),
        // ---- NURBS SSI / unroll / contour nodes (pure) --------------------
        spec("curve.srf_srf_intersect", "Surface-Surface Intersect", NodeCategory::Curve, true,
            "Pure node computing the intersection curves of two NURBS surfaces (tomo_nurbs::nurbs_surface_surface_intersect) within tolerance. Accepts exact NURBS surfaces/B-Rep faces or display meshes (their dominant plane is used).",
            vec![input("geometry_a", Geometry, empty_geometry()), input("geometry_b", Geometry, empty_geometry()), input("tolerance", Float, f(0.01))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("solid.unroll_srf", "Unroll Surface", Solid, true,
            "Pure node unrolling a developable NURBS surface into the plane z=0 (tomo_nurbs::nurbs_unroll_developable) at samples_u x samples_v grid steps, also reporting the relative area distortion. Accepts an exact NURBS surface/B-Rep face or a display mesh (its dominant plane is used).",
            vec![input("geometry", Geometry, empty_geometry()), input("samples_u", Int, i(16)), input("samples_v", Int, i(8))],
            vec![output("geometry", Geometry, empty_geometry()), output("distortion", Float, f(0.0))]),
        spec("curve.nurbs_contour", "NURBS Contour", NodeCategory::Curve, true,
            "Pure node cutting contour curves through a NURBS surface at parallel planes through origin normal to normal every spacing (tomo_nurbs::nurbs_contour_surface). Accepts an exact NURBS surface/B-Rep face or a display mesh (its dominant plane is used).",
            vec![input("geometry", Geometry, empty_geometry()), input("origin", Vec3, v(0.0, 0.0, 0.0)), input("normal", Vec3, v(0.0, 0.0, 1.0)), input("spacing", Float, f(1.0))],
            vec![output("curves", CurveList, empty_curve_list())]),
        // ---- B-Rep mass / curvature / plane split nodes (pure) -------
        spec("math.brep_mass_props", "B-Rep Mass Properties", Math, true,
            "Pure node reporting area, enclosed volume and centroid of a B-Rep solid or mesh (tomo_nurbs::brep_mass_properties), tessellated at 16x16 per face. Accepts an exact B-Rep or a display mesh; empty inputs fall back to a 2x2x2 box.",
            vec![input("geometry", Geometry, empty_geometry())],
            vec![output("area", Float, f(0.0)), output("volume", Float, f(0.0)), output("centroid", Vec3, v(0.0, 0.0, 0.0))]),
        spec("solid.brep_split_plane", "B-Rep Split by Plane", Solid, true,
            "Pure node splitting a B-Rep solid or mesh by the plane through origin with the given normal (tomo_nurbs::brep_split_with_plane); front is the positive side of the normal and back the negative side, each capped on the plane and tessellated to geometry. Empty inputs fall back to a 2x2x2 box.",
            vec![input("geometry", Geometry, empty_geometry()), input("origin", Vec3, v(0.0, 0.0, 0.0)), input("normal", Vec3, v(0.0, 0.0, 1.0))],
            vec![output("front", Geometry, empty_geometry()), output("back", Geometry, empty_geometry())]),
        spec("math.srf_curvature", "Surface Curvature", Math, true,
            "Pure node reporting Gaussian curvature K and mean curvature H of a NURBS surface at fractions u and v of its parameter domains (tomo_nurbs::nurbs_surface_gaussian_mean_curvature). Accepts exact NURBS surfaces/B-Rep faces or display meshes (their dominant plane is used).",
            vec![input("geometry", Geometry, empty_geometry()), input("u", Float, f(0.5)), input("v", Float, f(0.5))],
            vec![output("gaussian", Float, f(0.0)), output("mean", Float, f(0.0))]),
        // ---- Parametric architecture Q-15A nodes (pure) ------------------
        spec("curve.voronoi_2d", "Voronoi 2D Cells", NodeCategory::Curve, true,
            "Pure node computing bounded 2D Voronoi cells (tomo_geom::voronoi_cells_2d) for the XY projections of points, clipped to bounds_min..bounds_max (z=0) and returned as closed curves. Empty points fall back to five canonical sites.",
            vec![input("points", Vec3List, empty_vec3_list()), input("bounds_min", Vec3, v(0.0, 0.0, 0.0)), input("bounds_max", Vec3, v(10.0, 10.0, 0.0))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("solid.delaunay_mesh", "Delaunay Mesh", Solid, true,
            "Pure node Delaunay-triangulating the XY projections of points (tomo_geom::delaunay_triangulation_2d), preserving z coordinates. Empty points fall back to a canonical 4x4 grid.",
            vec![input("points", Vec3List, empty_vec3_list())],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.convex_hull_3d", "Convex Hull 3D", Solid, true,
            "Pure node building the 3D convex hull (tomo_geom::convex_hull_3d) of points as a closed mesh. Empty points fall back to the unit-cube corners.",
            vec![input("points", Vec3List, empty_vec3_list())],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.diagrid_frame", "Diagrid Frame", Solid, true,
            "Pure node building a tapered cylindrical diagrid tower frame (tomo_geom::diagrid_frame_mesh) from z=0 to height with ring, vertical and diagonal tube members.",
            vec![input("radius_bottom", Float, f(8.0)), input("radius_top", Float, f(5.0)), input("height", Float, f(20.0)), input("u_divisions", Int, i(12)), input("v_divisions", Int, i(6)), input("member_radius", Float, f(0.18))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.waffle_ribs", "Waffle Ribs", Solid, true,
            "Pure node building an nx by ny waffle rib grid (tomo_geom::waffle_ribs_from_mesh) inside the bounding box of geometry, rib thickness clamped to the cell size. Empty geometry falls back to a 2x2x2 box.",
            vec![input("geometry", Geometry, empty_geometry()), input("nx", Int, i(4)), input("ny", Int, i(4)), input("thickness", Float, f(0.18))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("math.attractor_field", "Attractor Field", Math, true,
            "Pure node computing smooth attractor weights (tomo_geom::attractor_field_weights) for points from the nearest attractor within radius, remapped to min_val..=max_val as a float list. Empty points or attractors fall back to canonical samples.",
            vec![input("points", Vec3List, empty_vec3_list()), input("attractors", Vec3List, empty_vec3_list()), input("radius", Float, f(6.0)), input("min_val", Float, f(0.0)), input("max_val", Float, f(1.0))],
            vec![output("values", FloatList, empty_float_list())]),
        spec("solid.geodesic_dome", "Geodesic Dome", Solid, true,
            "Pure node building a geodesic dome (tomo_geom::geodesic_dome_mesh) of the given radius about center, each icosahedral face subdivided frequency^2 times and projected to the sphere.",
            vec![input("center", Vec3, v(0.0, 0.0, 5.0)), input("radius", Float, f(5.0)), input("frequency", Int, i(3))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("curve.hex_grid", "Hex Grid", NodeCategory::Curve, true,
            "Pure node laying out a pointy-top hexagonal tiling (tomo_geom::hex_grid_curves) of cols by rows closed hexagons with the given radius from origin.",
            vec![input("origin", Vec3, v(0.0, 0.0, 0.0)), input("cols", Int, i(6)), input("rows", Int, i(4)), input("radius", Float, f(1.0))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("solid.spiral_stair", "Spiral Stair", Solid, true,
            "Pure node building a spiral stair (tomo_geom::spiral_stair_mesh) of annular tread prisms winding turns revolutions about center between inner_radius and outer_radius, rising to height over steps treads.",
            vec![input("center", Vec3, v(0.0, 0.0, 0.0)), input("inner_radius", Float, f(1.5)), input("outer_radius", Float, f(4.0)), input("height", Float, f(6.0)), input("turns", Float, f(1.5)), input("steps", Int, i(24))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.voxel_massing", "Voxel Massing", Solid, true,
            "Pure node voxel-remeshing geometry into surface cubes of voxel_size (tomo_geom::mesh_voxel_remesh) aligned to the bounding-box minimum. Empty geometry falls back to a 2x2x2 box.",
            vec![input("geometry", Geometry, empty_geometry()), input("voxel_size", Float, f(0.5))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("math.solar_incidence", "Solar Incidence", Math, true,
            "Pure node reporting per-triangle solar incidence (tomo_geom::solar_incidence_analysis): max(0, face normal . sun_dir) for every triangle as a float list. Empty geometry falls back to a 2x2x2 box.",
            vec![input("geometry", Geometry, empty_geometry()), input("sun_dir", Vec3, v(0.5, 0.5, 1.0))],
            vec![output("values", FloatList, empty_float_list())]),
        spec("curve.mesh_short_path", "Mesh Shortest Path", NodeCategory::Curve, true,
            "Pure node tracing the shortest edge path (tomo_geom::shortest_path_on_mesh) between start_vertex and end_vertex (indices into the mesh vertices) as a polyline curve. Empty geometry falls back to a 2x2x2 box.",
            vec![input("geometry", Geometry, empty_geometry()), input("start_vertex", Int, i(0)), input("end_vertex", Int, i(1))],
            vec![output("curve", Curve, empty_curve())]),
        spec("curve.isolines_2d", "Isolines 2D", NodeCategory::Curve, true,
            "Pure node extracting marching-squares isolines (tomo_geom::marching_squares_isolines) of the row-major values field (cols x rows) at level, mapped into bounds_min..bounds_max. Empty values fall back to a radial field over the grid.",
            vec![input("values", FloatList, empty_float_list()), input("cols", Int, i(16)), input("rows", Int, i(16)), input("bounds_min", Vec3, v(0.0, 0.0, 0.0)), input("bounds_max", Vec3, v(10.0, 10.0, 0.0)), input("level", Float, f(0.5))],
            vec![output("curves", CurveList, empty_curve_list())]),
        // ---- Architectural engineering Q-19A (pure) ----------------------
        spec("curve.boolean_2d", "Curve Boolean 2D", NodeCategory::Curve, true,
            "Pure node computing an exact planar boolean (tomo_geom::curve_boolean_2d) of two closed XY polylines: union, difference, intersection or xor. Empty curves fall back to two overlapping 4x4 squares.",
            vec![input("curve_a", Curve, empty_curve()), input("curve_b", Curve, empty_curve()), input("operation", String, s("union"))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("curve.offset_2d_miter", "Offset 2D Miter", NodeCategory::Curve, true,
            "Pure node offsetting a planar curve (tomo_geom::curve_offset_2d_miter) along its edge normals with miter joins, beveling corners whose miter ratio exceeds miter_limit. Empty curves fall back to a 4x4 square.",
            vec![input("curve", Curve, empty_curve()), input("distance", Float, f(0.5)), input("miter_limit", Float, f(4.0))],
            vec![output("curve", Curve, empty_curve())]),
        spec("math.section_props_2d", "2D Section Properties", NodeCategory::Math, true,
            "Pure node computing exact Green's-theorem section properties (tomo_geom::cross_section_properties_2d) of a planar curve polygon: area, perimeter, centroid, centroidal moments and section moduli. Empty curves fall back to a 2x4 rectangle.",
            vec![input("curve", Curve, empty_curve())],
            vec![output("area", Float, f(0.0)), output("perimeter", Float, f(0.0)), output("centroid", Vec3, v(0.0, 0.0, 0.0)), output("ixx", Float, f(0.0)), output("iyy", Float, f(0.0)), output("section_modulus_x", Float, f(0.0)), output("section_modulus_y", Float, f(0.0))]),
        spec("curve.shadow_footprint", "Shadow Footprint", NodeCategory::Curve, true,
            "Pure node casting shadow footprint hulls (tomo_geom::shadow_cast_polygons) of geometry onto ground_z along -sun_dir (sun_dir points toward the sun). Empty geometry falls back to a 2x2x4 box on z=0..4.",
            vec![input("geometry", Geometry, empty_geometry()), input("sun_dir", Vec3, v(0.5, -0.5, 1.0)), input("ground_z", Float, f(0.0))],
            vec![output("curves", CurveList, empty_curve_list()), output("area", Float, f(0.0))]),
        spec("solid.code_stair_run", "Code-Checked Stair Run", Solid, true,
            "Pure node building a code-checked straight stair flight (tomo_geom::code_stair_run_mesh) of solid treads/risers over a sloped waist slab plus top landing, with Blondel comfort and compliance outputs.",
            vec![input("width", Float, f(1.2)), input("rise", Float, f(0.17)), input("tread", Float, f(0.29)), input("steps", Int, i(12)), input("landing_depth", Float, f(1.5))],
            vec![output("geometry", Geometry, empty_geometry()), output("blondel", Float, f(0.0)), output("compliant", Bool, b(false))]),
        // ---- Solar + Grasshopper list operators Q-20A (pure) -------------
        spec("list.cull_pattern", "Cull Pattern", NodeCategory::List, true,
            "Pure node keeping the points (and paired values) whose cycling bool pattern entry parsed from pattern (e.g. \"1,0\") is true (tomo_geom::cull_by_pattern).",
            vec![input("points", Vec3List, empty_vec3_list()), input("values", FloatList, empty_float_list()), input("pattern", String, s("1,0"))],
            vec![output("points", Vec3List, empty_vec3_list()), output("values", FloatList, empty_float_list()), output("count", Int, i(0))]),
        spec("list.dispatch", "Dispatch List", NodeCategory::List, true,
            "Pure node splitting points into the true-pattern and false-pattern sublists (tomo_geom::dispatch_by_pattern) for the cycling bool pattern parsed from pattern (e.g. \"1,0\").",
            vec![input("points", Vec3List, empty_vec3_list()), input("pattern", String, s("1,0"))],
            vec![output("list_a", Vec3List, empty_vec3_list()), output("list_b", Vec3List, empty_vec3_list())]),
        spec("list.shift", "Shift List", NodeCategory::List, true,
            "Pure node shifting points by offset (tomo_geom::shift_list): a positive offset moves the head of the list to the tail; wrap cycles instead of dropping items.",
            vec![input("points", Vec3List, empty_vec3_list()), input("offset", Int, i(1)), input("wrap", Bool, b(true))],
            vec![output("points", Vec3List, empty_vec3_list())]),
        spec("list.weave", "Weave Lists", NodeCategory::List, true,
            "Pure node weaving list_a and list_b (tomo_geom::weave_lists) by the cycling 0/1 pattern parsed from pattern (e.g. \"0,1\"); every item of both lists appears once.",
            vec![input("list_a", Vec3List, empty_vec3_list()), input("list_b", Vec3List, empty_vec3_list()), input("pattern", String, s("0,1"))],
            vec![output("points", Vec3List, empty_vec3_list())]),
        spec("list.jitter", "Jitter List", NodeCategory::List, true,
            "Pure node deterministically shuffling points and their paired values with the same permutation (tomo_geom::jitter_list, key i + strength * N * rand(-0.5..0.5) from seed). Strength 0 is the identity.",
            vec![input("points", Vec3List, empty_vec3_list()), input("values", FloatList, empty_float_list()), input("strength", Float, f(0.5)), input("seed", Int, i(42))],
            vec![output("points", Vec3List, empty_vec3_list()), output("values", FloatList, empty_float_list())]),
        spec("list.sub_list", "SubList / Reverse", NodeCategory::List, true,
            "Pure node taking points[start..end] (end exclusive, clamped) and optionally reversing it (tomo_geom::sub_list).",
            vec![input("points", Vec3List, empty_vec3_list()), input("start", Int, i(0)), input("end", Int, i(4)), input("reverse", Bool, b(false))],
            vec![output("points", Vec3List, empty_vec3_list()), output("count", Int, i(0))]),
        spec("math.sun_position", "Solar Position", NodeCategory::Math, true,
            "Pure node computing the solar position (tomo_geom::compute_solar_position) for latitude, month, day and solar hour: unit sun_dir toward the sun (north rotated by north_angle), azimuth clockwise from north, altitude and daylight hours.",
            vec![input("latitude", Float, f(39.9)), input("month", Int, i(6)), input("day", Int, i(21)), input("hour", Float, f(12.0)), input("north_angle", Float, f(0.0))],
            vec![output("sun_dir", Vec3, v(0.0, 0.0, 1.0)), output("azimuth", Float, f(0.0)), output("altitude", Float, f(0.0)), output("daylight_hours", Float, f(0.0))]),
        // ---- Form finding & spatial analysis Q-21A (pure) ------------------
        spec("solid.minimal_surface", "TPMS Minimal Surface", Solid, true,
            "Pure node extracting a TPMS minimal surface (tomo_geom::tpms_minimal_surface_mesh) of kind gyroid/schwarz_p/schwarz_d by marching tetrahedra over a size cube with periods, resolution (6..=24) and iso_level.",
            vec![input("kind", String, s("gyroid")), input("size", Float, f(8.0)), input("periods", Float, f(1.5)), input("resolution", Int, i(10)), input("iso_level", Float, f(0.0))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.tensile_membrane", "Tensile Membrane", Solid, true,
            "Pure node relaxing a Kangaroo-style tensile membrane (tomo_geom::tensile_membrane_relax) on an nx x ny grid (4..=32) with pinned corners [high_z, high_z, low_z, low_z], load_z sag and iterations (1..=200).",
            vec![input("width", Float, f(12.0)), input("depth", Float, f(10.0)), input("nx", Int, i(12)), input("ny", Int, i(10)), input("high_z", Float, f(5.0)), input("low_z", Float, f(1.0)), input("load_z", Float, f(-0.08)), input("iterations", Int, i(40))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.space_frame", "Space Frame Truss", Solid, true,
            "Pure node building a double-layer octahedral space frame (tomo_geom::space_frame_truss_mesh): top chords at depth_z, offset bottom chords at z=0 and diagonal struts of member_radius, merged into one mesh.",
            vec![input("width", Float, f(16.0)), input("depth", Float, f(12.0)), input("depth_z", Float, f(1.8)), input("nx", Int, i(6)), input("ny", Int, i(4)), input("member_radius", Float, f(0.1))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("solid.louvre_facade", "Kinetic Louvre Facade", Solid, true,
            "Pure node generating count sun-tracking louvre blades (tomo_geom::kinetic_louvre_facade_mesh) over width x height: horizontal blades stack in Z, vertical in X, each tilted with its normal toward sun_dir.",
            vec![input("width", Float, f(14.0)), input("height", Float, f(6.0)), input("count", Int, i(14)), input("blade_depth", Float, f(0.45)), input("sun_dir", Vec3, v(0.5, -0.5, 1.0)), input("horizontal", Bool, b(true))],
            vec![output("geometry", Geometry, empty_geometry())]),
        spec("curve.streamlines_2d", "2D Field Streamlines", NodeCategory::Curve, true,
            "Pure node integrating 2D radial+vortex field streamlines (tomo_geom::vector_field_streamlines_2d, RK2 midpoint) from seeds around attractors with step_size, steps and vortex strength. Empty lists fall back to four seeds spiralling into the origin.",
            vec![input("attractors", Vec3List, empty_vec3_list()), input("seeds", Vec3List, empty_vec3_list()), input("step_size", Float, f(0.4)), input("steps", Int, i(24)), input("vortex", Float, f(0.5))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("curve.medial_axis_2d", "2D Medial Axis Spine", NodeCategory::Curve, true,
            "Pure node extracting the medial-axis skeleton (tomo_geom::medial_axis_skeleton_2d) of a closed 2D polygon from a distance-to-boundary ridge grid (resolution 8..=32), chained into spine curves. Empty curves fall back to an 8x4 rectangle.",
            vec![input("curve", Curve, empty_curve()), input("resolution", Int, i(14))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("math.viewshed_isovist", "2D Viewshed Isovist", NodeCategory::Math, true,
            "Pure node casting radial viewshed rays (tomo_geom::viewshed_isovist_2d, 16..=360) from observer against obstacle curves out to max_radius, emitting the closed visibility polygon with area, perimeter and compactness = 4*pi*area/perimeter^2.",
            vec![input("observer", Vec3, v(0.0, 0.0, 0.0)), input("obstacles", CurveList, empty_curve_list()), input("max_radius", Float, f(15.0)), input("rays", Int, i(72))],
            vec![output("curve", Curve, empty_curve()), output("area", Float, f(0.0)), output("perimeter", Float, f(0.0)), output("compactness", Float, f(0.0))]),
        spec("math.daylight_factor", "Daylight Sky View Factor", NodeCategory::Math, true,
            "Pure node computing per-point sky view factors (tomo_geom::daylight_sky_view_factor) by Fibonacci upper-hemisphere ray casting (8..=128 rays) against context geometry, plus their average. Empty points/context fall back to three points under a canopy slab.",
            vec![input("points", Vec3List, empty_vec3_list()), input("context", Geometry, empty_geometry()), input("sky_rays", Int, i(32))],
            vec![output("values", FloatList, empty_float_list()), output("average", Float, f(0.0))]),
        // ---- MIT UNA & UCL Space Syntax Q-24A (pure) ---------------------
        spec("math.una_reach_gravity", "UNA Reach & Gravity", NodeCategory::Math, true,
            "Pure node computing MIT UNA reach and gravity scores (tomo_geom::una_urban_v9::una_reach_all / una_gravity_all) for every node of an nx x ny pedestrian street grid within radius with distance-decay beta.",
            vec![input("width", Float, f(120.0)), input("depth", Float, f(100.0)), input("nx", Int, i(4)), input("ny", Int, i(4)), input("radius", Float, f(80.0)), input("beta", Float, f(0.01)), input("diagonals", Bool, b(true))],
            vec![output("reach", FloatList, empty_float_list()), output("gravity", FloatList, empty_float_list()), output("mean_gravity", Float, f(0.0)), output("max_reach", Float, f(0.0))]),
        spec("math.una_betweenness", "UNA Pedestrian Betweenness", NodeCategory::Math, true,
            "Pure node computing MIT UNA pedestrian betweenness (tomo_geom::una_urban_v9::una_betweenness_within_radius) for every node of an nx x ny street grid within radius, plus the peak value and the street-network curves.",
            vec![input("width", Float, f(120.0)), input("depth", Float, f(100.0)), input("nx", Int, i(4)), input("ny", Int, i(4)), input("radius", Float, f(100.0)), input("diagonals", Bool, b(true))],
            vec![output("values", FloatList, empty_float_list()), output("peak", Float, f(0.0)), output("curves", CurveList, empty_curve_list())]),
        spec("math.una_closeness_straightness", "UNA Closeness & Straightness", NodeCategory::Math, true,
            "Pure node computing MIT UNA closeness and straightness (tomo_geom::una_urban_v9::una_closeness_and_straightness) for every node of an nx x ny street grid within radius, plus the mean straightness.",
            vec![input("width", Float, f(120.0)), input("depth", Float, f(100.0)), input("nx", Int, i(4)), input("ny", Int, i(4)), input("radius", Float, f(120.0)), input("diagonals", Bool, b(true))],
            vec![output("closeness", FloatList, empty_float_list()), output("straightness", FloatList, empty_float_list()), output("mean_straightness", Float, f(0.0))]),
        spec("math.una_huff_patronage", "UNA Huff Retail Patronage", NodeCategory::Math, true,
            "Pure node placing anchor_count retail anchors on the highest-gravity nodes of an nx x ny street grid and summing Huff expected visits (tomo_geom::una_urban_v9::una_huff_expected_visits) per anchor over every origin node with distance-decay beta.",
            vec![input("width", Float, f(120.0)), input("depth", Float, f(100.0)), input("nx", Int, i(4)), input("ny", Int, i(4)), input("anchor_count", Int, i(3)), input("radius", Float, f(120.0)), input("beta", Float, f(0.015))],
            vec![output("patronage", FloatList, empty_float_list()), output("anchor_positions", Vec3List, empty_vec3_list()), output("total_visits", Float, f(0.0))]),
        spec("solid.commercial_cluster", "UNA Commercial Cluster", Solid, true,
            "Pure node generating a UNA commercial cluster (tomo_geom::una_urban_v9::generate_commercial_cluster): gravity/betweenness place anchor hubs and plazas on an nx x ny street grid, floors scale to target_far, emitting buildings mesh, plaza slabs, street curves and achieved FAR.",
            vec![input("site_width", Float, f(120.0)), input("site_depth", Float, f(90.0)), input("nx", Int, i(4)), input("ny", Int, i(3)), input("anchor_count", Int, i(3)), input("target_far", Float, f(2.2)), input("beta", Float, f(0.012))],
            vec![output("geometry", Geometry, empty_geometry()), output("plazas", Geometry, empty_geometry()), output("streets", CurveList, empty_curve_list()), output("mean_gravity", Float, f(0.0)), output("peak_betweenness", Float, f(0.0)), output("achieved_far", Float, f(0.0))]),
        spec("math.vga_analysis", "Space Syntax VGA", NodeCategory::Math, true,
            "Pure node running depthmapX-style Visibility Graph Analysis (tomo_geom::space_syntax_v9::compute_vga_analysis) over a cols x rows grid between bounds_min and bounds_max against obstacle curves, emitting per-cell integration, connectivity and mean depth plus intelligibility R^2.",
            vec![input("bounds_min", Vec3, v(0.0, 0.0, 0.0)), input("bounds_max", Vec3, v(40.0, 30.0, 0.0)), input("cols", Int, i(10)), input("rows", Int, i(8)), input("obstacles", CurveList, empty_curve_list())],
            vec![output("integration", FloatList, empty_float_list()), output("connectivity", FloatList, empty_float_list()), output("mean_depth", FloatList, empty_float_list()), output("intelligibility_r2", Float, f(0.0)), output("mean_integration", Float, f(0.0))]),
        spec("math.axial_analysis", "Space Syntax Axial Analysis", NodeCategory::Math, true,
            "Pure node running axial analysis (tomo_geom::space_syntax_v9::compute_axial_analysis) over axial_lines curves: per-line integration, normalized shortest-path choice on the intersection graph, connectivity and intelligibility R^2.",
            vec![input("axial_lines", CurveList, empty_curve_list())],
            vec![output("integration", FloatList, empty_float_list()), output("choice", FloatList, empty_float_list()), output("connectivity", FloatList, empty_float_list()), output("intelligibility_r2", Float, f(0.0))]),
        spec("curve.syntax_agents", "Space Syntax Vision Agents", NodeCategory::Curve, true,
            "Pure node simulating vision agents (tomo_geom::space_syntax_v9::simulate_space_syntax_agents) wandering the VGA visibility graph of bounds_min..bounds_max (cols x rows, obstacles) for steps with a deterministic seed.",
            vec![input("bounds_min", Vec3, v(0.0, 0.0, 0.0)), input("bounds_max", Vec3, v(40.0, 30.0, 0.0)), input("cols", Int, i(10)), input("rows", Int, i(8)), input("obstacles", CurveList, empty_curve_list()), input("agent_count", Int, i(8)), input("steps", Int, i(20)), input("seed", Int, i(42))],
            vec![output("curves", CurveList, empty_curve_list())]),
        spec("solid.commercial_floorplan", "Space Syntax Commercial Floorplan", Solid, true,
            "Pure node generating a depthmapX-certified commercial floorplan (tomo_geom::space_syntax_v9::generate_commercial_floorplan): anchor and inline shops around a central atrium, emitting merged and floor meshes, wall/corridor curves, shop count and VGA integration.",
            vec![input("width", Float, f(60.0)), input("depth", Float, f(40.0)), input("anchor_count", Int, i(2)), input("atrium_ratio", Float, f(0.22)), input("target_shops", Int, i(12))],
            vec![output("geometry", Geometry, empty_geometry()), output("floor", Geometry, empty_geometry()), output("walls", CurveList, empty_curve_list()), output("corridors", CurveList, empty_curve_list()), output("shop_count", Int, i(0)), output("mean_integration", Float, f(0.0)), output("intelligibility_r2", Float, f(0.0))]),
        spec("solid.heatmap_grid", "Spatial Heatmap Mesh", Solid, true,
            "Pure node building a spatial heatmap mesh over a cols x rows grid between bounds_min and bounds_max: each grid vertex rises to elevation + normalized(values) * height_scale (values padded/extended deterministically when short).",
            vec![input("bounds_min", Vec3, v(0.0, 0.0, 0.0)), input("bounds_max", Vec3, v(40.0, 30.0, 0.0)), input("cols", Int, i(10)), input("rows", Int, i(8)), input("values", FloatList, empty_float_list()), input("elevation", Float, f(0.1)), input("height_scale", Float, f(2.5))],
            vec![output("geometry", Geometry, empty_geometry()), output("min_val", Float, f(0.0)), output("max_val", Float, f(0.0))]),
        spec("math.tregenza_sky_dome", "Tregenza Sky Dome", NodeCategory::Math, true,
            "Pure node computing the 145-patch Tregenza sky dome (tomo_geom::microclimate_v9::tregenza_sky_dome) at a latitude with ground albedo and cloud cover, emitting per-patch annual radiation plus total GHI and direct fraction.",
            vec![input("latitude", Float, f(39.9)), input("albedo", Float, f(0.2)), input("cloud_cover", Float, f(0.25))],
            vec![output("patch_radiation", FloatList, empty_float_list()), output("annual_ghi", Float, f(0.0)), output("direct_fraction", Float, f(0.0))]),
        spec("math.solar_radiation_grid", "Annual Solar Radiation", NodeCategory::Math, true,
            "Pure node computing annual solar radiation (tomo_geom::microclimate_v9::compute_solar_radiation_grid) over a width x depth grid at cols x rows against obstacle meshes, emitting per-cell kWh/m2, mean/max values, shaded ratio and a Turbo heatmap mesh.",
            vec![input("width", Float, f(80.0)), input("depth", Float, f(60.0)), input("cols", Int, i(12)), input("rows", Int, i(10)), input("latitude", Float, f(39.9)), input("obstacles", GeometryList, empty_geometry_list())],
            vec![output("radiation_kwh", FloatList, empty_float_list()), output("mean_kwh", Float, f(0.0)), output("max_kwh", Float, f(0.0)), output("shaded_ratio", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.wind_canyon", "Urban Wind Canyon", NodeCategory::Math, true,
            "Screens pedestrian wind over a grid. The exterior_mask aligns with wind_speeds (1 = exterior, 0 = footprint). Only exterior cells count toward mean speed, peak and the share at or below 4 m/s. When has_exterior is false these three Float outputs are unavailable (0 placeholders).",
            vec![input("width", Float, f(80.0)), input("depth", Float, f(60.0)), input("cols", Int, i(12)), input("rows", Int, i(10)), input("wind_speed", Float, f(4.5)), input("wind_dir_deg", Float, f(315.0)), input("obstacles", GeometryList, empty_geometry_list())],
            vec![output("wind_speeds", FloatList, empty_float_list()), output("mean_speed", Float, f(0.0)), output("venturi_peak", Float, f(0.0)), output("comfort_ratio", Float, f(0.0)), output("heatmap", Geometry, empty_geometry()), output("exterior_mask", FloatList, empty_float_list()), output("eligible_cells", Int, i(0)), output("excluded_cells", Int, i(0)), output("qualifying_cells", Int, i(0)), output("has_exterior", Bool, b(false))]),
        spec("math.utci_comfort", "UTCI Thermal Comfort", NodeCategory::Math, true,
            "Pure node computing the UTCI thermal comfort index (tomo_geom::microclimate_v9::compute_utci_comfort) from air temperature, relative humidity, per-cell wind speeds and solar radiation, emitting UTCI values, mean UTCI and the comfortable (9..26 C) ratio.",
            vec![input("air_temp_c", Float, f(28.0)), input("rel_humidity", Float, f(55.0)), input("wind_speeds", FloatList, empty_float_list()), input("radiation_kwh", FloatList, empty_float_list())],
            vec![output("utci_values", FloatList, empty_float_list()), output("mean_utci", Float, f(0.0)), output("comfortable_ratio", Float, f(0.0))]),
        spec("solid.solar_courtyard", "Solar-Optimized Courtyard Block", Solid, true,
            "Pure node generating a solar-optimized courtyard block (tomo_geom::microclimate_v9::generate_solar_courtyard): a stepped 4-wing perimeter block with terraced setbacks and roof PV canopies targeting a floor-area ratio, emitting geometry, solar heatmap, achieved FAR, courtyard sun hours and PV yield.",
            vec![input("site_w", Float, f(100.0)), input("site_d", Float, f(80.0)), input("target_far", Float, f(2.6)), input("latitude", Float, f(39.9)), input("south_step_ratio", Float, f(0.45))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("achieved_far", Float, f(0.0)), output("courtyard_sun_hours", Float, f(0.0)), output("pv_yield_mwh", Float, f(0.0))]),
        spec("solid.wind_streamlines", "Urban Wind Streamline Ribbons", Solid, true,
            "Pure node integrating potential-flow wind streamlines (tomo_geom::microclimate_v9::generate_wind_streamlines) across a width x depth domain around obstacle meshes, emitting colored ribbon geometry at pedestrian height and the streamline curves.",
            vec![input("width", Float, f(80.0)), input("depth", Float, f(60.0)), input("wind_dir_deg", Float, f(315.0)), input("wind_speed", Float, f(4.5)), input("ribbon_count", Int, i(9)), input("obstacles", GeometryList, empty_geometry_list())],
            vec![output("geometry", Geometry, empty_geometry()), output("curves", CurveList, empty_curve_list())]),
        spec("math.egress_dijkstra", "Fire Egress Travel Distance", NodeCategory::Math, true,
            "Pure node computing multi-source Dijkstra fire egress travel distances (tomo_geom::building_code_v9::compute_egress_dijkstra) over a width x depth grid at cols x rows against obstacle meshes, checking the IBC 60 m sprinklered / 30 m unsprinklered travel limit and emitting per-cell distances, max travel, compliance and a depthmapX heatmap mesh.",
            vec![input("width", Float, f(48.0)), input("depth", Float, f(36.0)), input("cols", Int, i(16)), input("rows", Int, i(12)), input("sprinklered", Bool, b(true)), input("obstacles", GeometryList, empty_geometry_list())],
            vec![output("distances_m", FloatList, empty_float_list()), output("max_travel_m", Float, f(0.0)), output("ibc_compliant", Bool, b(false)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.daylight_depth_check", "Perimeter Daylight Zone", NodeCategory::Math, true,
            "Pure node computing EN 17037 perimeter daylight depth (tomo_geom::building_code_v9::compute_daylight_depth) over a width x depth grid at cols x rows against obstacle meshes, emitting per-cell depths, mean depth, the daylit ratio within 2.5 x floor_height and a viridis heatmap mesh.",
            vec![input("width", Float, f(48.0)), input("depth", Float, f(36.0)), input("cols", Int, i(16)), input("rows", Int, i(12)), input("floor_height", Float, f(4.0)), input("obstacles", GeometryList, empty_geometry_list())],
            vec![output("depths_m", FloatList, empty_float_list()), output("mean_depth_m", Float, f(0.0)), output("daylit_ratio", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("solid.core_floorplan", "High-Rise Core & Leasing Floorplan", Solid, true,
            "Pure node generating a high-rise core and leasing floorplan (tomo_geom::building_code_v9::generate_core_floorplan): central structural core, elevator bank, dual egress stairs, perimeter columns and glazing, lease demising walls and a loop corridor, emitting geometry, egress heatmap, corridors, core efficiency, max egress distance and daylit ratio.",
            vec![input("width", Float, f(48.0)), input("depth", Float, f(36.0)), input("floors", Int, i(24)), input("floor_height", Float, f(4.0)), input("lease_bays", Int, i(8))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("corridors", CurveList, empty_curve_list()), output("core_efficiency", Float, f(0.0)), output("max_egress_m", Float, f(0.0)), output("daylit_ratio", Float, f(0.0))]),
        spec("solid.parking_layout", "Automated Underground Parking Layout", Solid, true,
            "Pure node generating an underground parking layout (tomo_geom::building_code_v9::generate_parking_layout): double-loaded 90-degree modules with ADA bays, an 8.1 m column grid, stall stripes and an entry ramp pad, emitting geometry, drive-aisle curves, stall count and area per stall.",
            vec![input("width", Float, f(72.0)), input("depth", Float, f(54.0)), input("stall_w", Float, f(2.5)), input("stall_d", Float, f(5.2)), input("aisle_w", Float, f(6.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("aisles", CurveList, empty_curve_list()), output("stall_count", Int, i(0)), output("area_per_stall", Float, f(0.0))]),
        // ---- Structural Topology & Timber Shells Q-28A (pure) --------------
        spec("math.truss_fea_3d", "3D Truss Linear FEA", NodeCategory::Math, true,
            "Pure node solving a 3D Warren-Pratt space truss (tomo_geom::structural_v9::compute_truss_fea_3d) by conjugate-gradient direct stiffness FEA with pinned/roller end supports, emitting member axial forces, max deflection and span ratio, peak utilization, mass, embodied carbon and a Turbo utilization heatmap.",
            vec![input("span", Float, f(24.0)), input("width", Float, f(4.0)), input("depth", Float, f(2.4)), input("bays", Int, i(8)), input("load_kn", Float, f(120.0)), input("material_code", Int, i(0))],
            vec![output("member_forces_kn", FloatList, empty_float_list()), output("max_deflection_mm", Float, f(0.0)), output("deflection_ratio", Float, f(0.0)), output("max_utilization", Float, f(0.0)), output("total_mass_kg", Float, f(0.0)), output("embodied_carbon_kg", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.thrust_network_vault", "ETH Thrust Network Vault", NodeCategory::Math, true,
            "Pure node running ETH BRG force-density thrust network analysis (tomo_geom::structural_v9::compute_thrust_network_vault) over a grid with pinned corners and stiff perimeter arches, emitting lifted heights, crown height, horizontal thrust, peak compression, shell volume and a viridis compression heatmap.",
            vec![input("span_x", Float, f(24.0)), input("span_y", Float, f(24.0)), input("nx", Int, i(12)), input("ny", Int, i(12)), input("load_kn_m2", Float, f(6.0)), input("force_density", Float, f(18.0))],
            vec![output("heights_m", FloatList, empty_float_list()), output("crown_height_m", Float, f(0.0)), output("horizontal_thrust_kn", Float, f(0.0)), output("max_compression_mpa", Float, f(0.0)), output("shell_volume_m3", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.embodied_carbon_lca", "Embodied Carbon LCA (A1-A3)", NodeCategory::Math, true,
            "Pure node assessing EN 15978 A1-A3 upfront structural embodied carbon (tomo_geom::structural_v9::compute_embodied_carbon_lca) against the RIBA 2030 Climate Challenge for mass-timber, hybrid, steel or concrete systems with span and height penalties, emitting intensity, total tonnes, timber-vs-concrete savings, compliance and the four-system comparison.",
            vec![input("gfa_m2", Float, f(4800.0)), input("floors", Int, i(6)), input("span_m", Float, f(9.0)), input("system_code", Int, i(0))],
            vec![output("carbon_intensity_kg_m2", Float, f(0.0)), output("total_co2e_tonnes", Float, f(0.0)), output("timber_vs_rc_savings_pct", Float, f(0.0)), output("riba_2030_compliant", Float, f(0.0)), output("comparison_kg_m2", FloatList, empty_float_list())]),
        spec("solid.funicular_vault_shell", "Funicular Compression Vault", Solid, true,
            "Pure node generating a funicular compression vault (tomo_geom::structural_v9::generate_funicular_vault_shell): variable-thickness extruded shell with a central oculus, masonry corner buttresses and diagonal/perimeter/cross thrust ribs, plus a Turbo compression heatmap floating above the extrados, emitting geometry, heatmap, rib curves, crown height, thrust and embodied carbon.",
            vec![input("span_x", Float, f(28.0)), input("span_y", Float, f(24.0)), input("nx", Int, i(14)), input("ny", Int, i(12)), input("load_kn_m2", Float, f(6.5)), input("force_density", Float, f(16.0)), input("oculus_ratio", Float, f(0.18))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("ribs", CurveList, empty_curve_list()), output("crown_height_m", Float, f(0.0)), output("horizontal_thrust_kn", Float, f(0.0)), output("embodied_carbon_kg", Float, f(0.0))]),
        spec("solid.timber_gridshell", "Parametric Timber Gridshell", Solid, true,
            "Pure node generating a double-curved glulam diagrid gridshell (tomo_geom::structural_v9::generate_timber_gridshell) with U/V/diagonal lamellas, edge ring beams and corner pin pedestals, emitting geometry, a viridis utilization heatmap, diagonal lamella curves, max deflection, timber volume and embodied carbon.",
            vec![input("span_x", Float, f(32.0)), input("span_y", Float, f(22.0)), input("rise", Float, f(6.5)), input("grid_u", Int, i(10)), input("grid_v", Int, i(8)), input("section_m", Float, f(0.24))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("lamellas", CurveList, empty_curve_list()), output("max_deflection_mm", Float, f(0.0)), output("timber_volume_m3", Float, f(0.0)), output("embodied_carbon_kg", Float, f(0.0))]),
        spec("solid.topo_opt_cantilever", "SIMP Topology Optimization", Solid, true,
            "Pure node running SIMP topology optimization (tomo_geom::structural_v9::generate_topo_opt_cantilever) with Q4 plane-stress FEA, density filtering and optimality-criteria updates on a cantilever, extruding the kept elements into 3D blocks with a Turbo density heatmap, emitting geometry, heatmap, compliance ratio, achieved volume fraction and mass reduction.",
            vec![input("length", Float, f(18.0)), input("height", Float, f(6.0)), input("thickness", Float, f(1.2)), input("nx", Int, i(18)), input("ny", Int, i(6)), input("volume_fraction", Float, f(0.45))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("compliance_ratio", Float, f(0.0)), output("achieved_volume_fraction", Float, f(0.0)), output("mass_reduction_pct", Float, f(0.0))]),
        spec("math.sabine_eyring_rt60", "Sabine & Eyring RT60", NodeCategory::Math, true,
            "Pure node computing Sabine (1922) and Eyring (1930) reverberation time (tomo_geom::acoustics_v9::compute_sabine_eyring_rt60) from room volume, surface area, mean absorption and audience occupancy, with six octave-band RT60 values including ISO 9613-1 air absorption, the ISO 3382-1:2009 target deviation and a compliance flag for the hall type.",
            vec![input("volume_m3", Float, f(15000.0)), input("surface_area_m2", Float, f(4200.0)), input("mean_absorption", Float, f(0.22)), input("audience_count", Int, i(1200)), input("hall_type_code", Int, i(0))],
            vec![output("rt60_sabine_s", Float, f(0.0)), output("rt60_eyring_s", Float, f(0.0)), output("band_rt60_s", FloatList, empty_float_list()), output("optimal_deviation_s", Float, f(0.0)), output("iso3382_compliant", Float, f(0.0))]),
        spec("math.auditorium_raytrace", "Auditorium Image-Source Raytrace", NodeCategory::Math, true,
            "Pure node running Allen & Berkley (1979) image-source ray tracing (tomo_geom::acoustics_v9::compute_auditorium_raytrace) over a receiver grid with direct sound, ceiling/canopy and wall reflections plus second-order paths, emitting per-receiver clarity C80, mean C80, an STI estimate, early energy ratio, a Viridis C80 heatmap and reflection rays.",
            vec![input("length", Float, f(42.0)), input("width", Float, f(26.0)), input("height", Float, f(16.0)), input("cols", Int, i(14)), input("rows", Int, i(10)), input("canopy_tilt_deg", Float, f(12.0))],
            vec![output("clarity_c80_db", FloatList, empty_float_list()), output("mean_c80_db", Float, f(0.0)), output("mean_sti", Float, f(0.0)), output("early_energy_ratio", Float, f(0.0)), output("heatmap", Geometry, empty_geometry()), output("rays", CurveList, empty_curve_list())]),
        spec("solid.concert_hall_shell", "Parametric Concert Hall Shell", Solid, true,
            "Pure node generating a parametric concert hall shell (tomo_geom::acoustics_v9::generate_concert_hall_shell) with a timber stage, raked audience tiers, faceted diffuser ribs, rear balcony and tilted canopy panels, then coupling the Sabine/Eyring and image-source solvers to emit geometry, a C80 heatmap, rays, Eyring RT60, mean C80, mean STI and seat count.",
            vec![input("length", Float, f(44.0)), input("width", Float, f(26.0)), input("height", Float, f(16.0)), input("rake_deg", Float, f(10.0)), input("canopy_panels", Int, i(7)), input("canopy_tilt_deg", Float, f(12.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("rays", CurveList, empty_curve_list()), output("rt60_eyring_s", Float, f(0.0)), output("mean_c80_db", Float, f(0.0)), output("mean_sti", Float, f(0.0)), output("seat_count", Int, i(0))]),
        spec("solid.acoustic_canopy_array", "Acoustic Reflector Canopy Array", Solid, true,
            "Pure node generating a suspended acoustic reflector canopy array (tomo_geom::acoustics_v9::generate_acoustic_canopy_array) of angled timber panels with hanger rods focused on a target, emitting geometry, a Turbo coverage-gain heatmap, focus reflection rays, coverage uniformity and mean gain.",
            vec![input("span_x", Float, f(22.0)), input("span_y", Float, f(18.0)), input("mount_height", Float, f(11.5)), input("panel_rows", Int, i(5)), input("panel_cols", Int, i(4)), input("target_focus_y", Float, f(26.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("rays", CurveList, empty_curve_list()), output("coverage_uniformity", Float, f(0.0)), output("mean_gain_db", Float, f(0.0))]),
        // ---- 15-Minute City & TOD Q-30A2 (pure) ---------------------------
        spec("math.isochrone_walkshed", "15-Min Walkshed Isochrone", NodeCategory::Math, true,
            "Pure node computing a street-network 15-minute walkshed isochrone (tomo_geom::urban_15min_v9::compute_isochrone_walkshed) by Dijkstra over a width x depth grid at cols x rows around evenly spaced transit stops at a walking speed, emitting per-cell walk times, percentages within 5/10/15 minutes, mean walk time, a Viridis heatmap and octagonal 5/10/15-minute contours per stop.",
            vec![input("width", Float, f(600.0)), input("depth", Float, f(480.0)), input("cols", Int, i(16)), input("rows", Int, i(12)), input("walk_speed_mps", Float, f(1.35)), input("transit_stops", Int, i(2))],
            vec![output("walk_time_min", FloatList, empty_float_list()), output("pct_within_5min", Float, f(0.0)), output("pct_within_10min", Float, f(0.0)), output("pct_within_15min", Float, f(0.0)), output("mean_walk_min", Float, f(0.0)), output("heatmap", Geometry, empty_geometry()), output("contours", CurveList, empty_curve_list())]),
        spec("math.land_use_entropy", "Shannon Land-Use Diversity & 15-Min Score", NodeCategory::Math, true,
            "Pure node computing normalised Shannon land-use entropy and the weighted 15-minute-city score (tomo_geom::urban_15min_v9::compute_land_use_entropy) from residential, commercial, office, civic GFA, park area and site area, emitting entropy, jobs-housing ratio, net FAR, green space per capita and the city15 score.",
            vec![input("residential_gfa", Float, f(45000.0)), input("commercial_gfa", Float, f(18000.0)), input("office_gfa", Float, f(24000.0)), input("civic_gfa", Float, f(9000.0)), input("park_area_m2", Float, f(16000.0)), input("site_area_m2", Float, f(120000.0))],
            vec![output("shannon_entropy", Float, f(0.0)), output("jobs_housing_ratio", Float, f(0.0)), output("net_far", Float, f(0.0)), output("green_per_capita_m2", Float, f(0.0)), output("city15_score", Float, f(0.0))]),
        spec("solid.tod_district_masterplan", "TOD 15-Minute District Masterplan", Solid, true,
            "Pure node generating a transit-oriented 15-minute district masterplan (tomo_geom::urban_15min_v9::generate_tod_district_masterplan): a central station canopy plus a grid_cols x grid_rows field of mixed-use blocks with a TOD concentric density gradient and pocket-park parcels carved by park_ratio, emitting geometry, a walk-time heatmap, greenway curves, achieved FAR, city15 score, percentage within 10 minutes and total GFA.",
            vec![input("site_w", Float, f(360.0)), input("site_d", Float, f(280.0)), input("target_far", Float, f(3.2)), input("grid_cols", Int, i(6)), input("grid_rows", Int, i(4)), input("park_ratio", Float, f(0.22))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("greenways", CurveList, empty_curve_list()), output("achieved_far", Float, f(0.0)), output("city15_score", Float, f(0.0)), output("pct_within_10min", Float, f(0.0)), output("total_gfa_m2", Float, f(0.0))]),
        spec("solid.transit_corridor_blocks", "Transit Corridor Urban Blocks", Solid, true,
            "Pure node generating linear transit-corridor urban blocks (tomo_geom::urban_15min_v9::generate_transit_corridor_blocks) along a corridor with station pavilions spaced by station_spacing and stepped mixed-use streetwall blocks peaking near stations, emitting geometry, a Turbo catchment walk-time heatmap, corridor-axis curves, mean walk time, total GFA and station count.",
            vec![input("corridor_length", Float, f(320.0)), input("corridor_width", Float, f(140.0)), input("station_spacing", Float, f(160.0)), input("max_floors", Int, i(18)), input("street_width", Float, f(24.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("corridor_axis", CurveList, empty_curve_list()), output("mean_walk_min", Float, f(0.0)), output("total_gfa_m2", Float, f(0.0)), output("station_count", Int, i(0))]),
        // ---- Adaptive Facade & Robotic Timber Q-31A2 (pure) ----------------
        spec("math.adaptive_shading_solar", "Adaptive Facade Solar Shading", NodeCategory::Math, true,
            "Pure node computing adaptive solar shading (tomo_geom::adaptive_facade_v9::compute_adaptive_shading_solar) over a cols x rows facade grid at a given sun altitude/azimuth and target lux, emitting per-panel louver angles, unshaded and shaded SHGC kilowatts, cooling savings and daylight autonomy percentages, and a Turbo solar-load heatmap.",
            vec![input("facade_w", Float, f(48.0)), input("facade_h", Float, f(36.0)), input("cols", Int, i(12)), input("rows", Int, i(9)), input("sun_alt_deg", Float, f(42.0)), input("sun_az_deg", Float, f(150.0)), input("target_lux", Float, f(500.0))],
            vec![output("louver_angles_deg", FloatList, empty_float_list()), output("unshaded_shgc_kw", Float, f(0.0)), output("shaded_shgc_kw", Float, f(0.0)), output("cooling_savings_pct", Float, f(0.0)), output("daylight_autonomy_pct", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.robotic_timber_toolpath", "6-Axis Robotic Timber CNC Toolpath", NodeCategory::Math, true,
            "Pure node computing a 6-axis robotic timber CNC toolpath (tomo_geom::adaptive_facade_v9::compute_robotic_timber_toolpath) of finger-joint/dovetail beam profiles across bay_count bays of span_m with beam depth, kerf and feed rate, emitting joint count, total cut length, cycle time, waste ratio and closed toolpath curves.",
            vec![input("span_m", Float, f(18.0)), input("bay_count", Int, i(8)), input("beam_depth", Float, f(0.32)), input("kerf_mm", Float, f(4.5)), input("feed_rate_mm_s", Float, f(65.0))],
            vec![output("joint_count", Int, i(0)), output("total_cut_length_m", Float, f(0.0)), output("cycle_time_min", Float, f(0.0)), output("waste_ratio_pct", Float, f(0.0)), output("toolpaths", CurveList, empty_curve_list())]),
        spec("solid.kinetic_origami_facade", "Responsive Kinetic Origami Facade", Solid, true,
            "Pure node generating a responsive kinetic origami facade (tomo_geom::adaptive_facade_v9::generate_kinetic_origami_facade): a glazed curtain wall with folded origami blades and mullions driven by the adaptive shading solver at a given sun position, emitting geometry, a Turbo solar-load heatmap, sun rays, cooling savings, mean aperture ratio and panel count.",
            vec![input("facade_w", Float, f(42.0)), input("facade_h", Float, f(28.0)), input("cols", Int, i(10)), input("rows", Int, i(7)), input("sun_alt_deg", Float, f(38.0)), input("sun_az_deg", Float, f(145.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("sun_rays", CurveList, empty_curve_list()), output("cooling_savings_pct", Float, f(0.0)), output("mean_aperture_ratio", Float, f(0.0)), output("panel_count", Int, i(0))]),
        spec("solid.robotic_timber_pavilion", "Robotic Segmented Timber Pavilion", Solid, true,
            "Pure node generating a robotic segmented timber pavilion (tomo_geom::adaptive_facade_v9::generate_robotic_timber_pavilion): a double-curved cassette shell of rings x sectors timber cassettes with perimeter ribs and base pedestals, emitting geometry, a Viridis mitre-complexity heatmap, inset CNC kerf toolpaths, cassette count, total cut length and timber volume.",
            vec![input("span_x", Float, f(22.0)), input("span_y", Float, f(16.0)), input("rise", Float, f(5.8)), input("rings", Int, i(4)), input("sectors", Int, i(12))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("toolpaths", CurveList, empty_curve_list()), output("cassette_count", Int, i(0)), output("total_cut_length_m", Float, f(0.0)), output("timber_volume_m3", Float, f(0.0))]),
        // ---- Crowd Dynamics & Evacuation Q-32A2 (pure) ----------------------
        spec("math.social_force_crowd", "Helbing Social Force Crowd", NodeCategory::Math, true,
            "Pure node computing a deterministic Helbing & Molnar 1995 social-force crowd simulation (tomo_geom::crowd_pedsim_v9::compute_social_force_crowd) of agent_count pedestrians evacuating a hall_w x hall_d hall through an exit_width exit over steps timesteps, emitting peak density, mean speed, evacuation time, the Fruin LOS grade, a Turbo density heatmap and representative trajectories.",
            vec![input("hall_w", Float, f(40.0)), input("hall_d", Float, f(24.0)), input("agent_count", Int, i(60)), input("exit_width", Float, f(4.0)), input("steps", Int, i(50))],
            vec![output("peak_density_p_m2", Float, f(0.0)), output("mean_speed_mps", Float, f(0.0)), output("evacuation_time_s", Float, f(0.0)), output("fruin_los_grade", Int, i(0)), output("heatmap", Geometry, empty_geometry()), output("trajectories", CurveList, empty_curve_list())]),
        spec("math.fruin_los_audit", "Fruin LOS & NFPA 130 Audit", NodeCategory::Math, true,
            "Pure node computing a Fruin 1971 pedestrian LOS and NFPA 130 egress audit (tomo_geom::crowd_pedsim_v9::compute_fruin_los_audit) for occupants in a concourse_area_m2 concourse served by exit_count exits of exit_width_m along a corridor_width_m corridor, emitting density, specific flow, clearance time, the Fruin LOS code and NFPA 130 compliance (1 = compliant within 4 min).",
            vec![input("occupants", Int, i(1800)), input("corridor_width_m", Float, f(6.0)), input("exit_count", Int, i(4)), input("exit_width_m", Float, f(2.2)), input("concourse_area_m2", Float, f(2400.0))],
            vec![output("density_p_m2", Float, f(0.0)), output("specific_flow_p_m_min", Float, f(0.0)), output("clearance_time_min", Float, f(0.0)), output("fruin_los_code", Int, i(0)), output("nfpa130_compliant", Float, f(0.0))]),
        spec("solid.transit_concourse_hub", "Transit Concourse Crowd Hub", Solid, true,
            "Pure node generating a transit concourse crowd hub (tomo_geom::crowd_pedsim_v9::generate_transit_concourse_hub): a vaulted concourse hall with kiosks, escalator piers and gate portals dressed with the Helbing social-force crowd simulation, emitting geometry, a Turbo density heatmap, trajectories, peak density, evacuation time and the Fruin LOS grade.",
            vec![input("length", Float, f(64.0)), input("width", Float, f(32.0)), input("height", Float, f(12.0)), input("gate_count", Int, i(6)), input("agent_count", Int, i(72))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("trajectories", CurveList, empty_curve_list()), output("peak_density_p_m2", Float, f(0.0)), output("evacuation_time_s", Float, f(0.0)), output("fruin_los_grade", Int, i(0))]),
        spec("solid.stadium_vomitory_bowl", "Stadium Vomitory Egress Bowl", Solid, true,
            "Pure node generating a stadium vomitory egress bowl (tomo_geom::crowd_pedsim_v9::generate_stadium_vomitory_bowl): a tiered radial seating bowl between inner_radius and outer_radius with vomitory portals, driven by the Fruin/NFPA audit for occupants, emitting geometry, a Viridis clearance heatmap, radial flow paths, clearance time, peak density and seat count.",
            vec![input("outer_radius", Float, f(48.0)), input("inner_radius", Float, f(24.0)), input("tiers", Int, i(10)), input("vomitories", Int, i(8)), input("occupants", Int, i(6000))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("flow_paths", CurveList, empty_curve_list()), output("clearance_time_min", Float, f(0.0)), output("peak_density_p_m2", Float, f(0.0)), output("seat_count", Int, i(0))]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PinDirection, PinType};
    use std::collections::HashSet;

    fn find<'a>(catalog: &'a [NodeSpec], kind: &str) -> &'a NodeSpec {
        catalog
            .iter()
            .find(|s| s.kind == kind)
            .unwrap_or_else(|| panic!("missing node kind {kind}"))
    }

    #[test]
    fn catalog_kinds_are_unique_and_complete() {
        let catalog = node_catalog();
        let kinds: HashSet<&str> = catalog.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds.len(), catalog.len(), "duplicate node kinds");
        assert_eq!(catalog.len(), 261);
        for kind in [
            "event.on_build",
            "flow.branch",
            "flow.sequence",
            "input.float_slider",
            "input.int_slider",
            "input.bool_toggle",
            "input.vec3",
            "input.plane",
            "math.add",
            "math.sub",
            "math.mul",
            "math.div",
            "math.pow",
            "math.lerp",
            "math.clamp",
            "math.remap",
            "math.sin_cos",
            "math.make_vec3",
            "math.break_vec3",
            "math.graph_mapper",
            "curve.line",
            "curve.circle",
            "curve.rectangle",
            "curve.polygon",
            "curve.arc",
            "curve.helix",
            "curve.nurbs_wave",
            "curve.arc_plane",
            "curve.circle_plane",
            "curve.rectangle_plane",
            "curve.polyline",
            "curve.nurbs_points",
            "curve.rotate_axis",
            "solid.box",
            "solid.cylinder",
            "solid.sphere",
            "solid.cone",
            "solid.torus",
            "solid.plane",
            "solid.extrude",
            "solid.revolve",
            "solid.pipe",
            "solid.loft_tower",
            "solid.beam",
            "solid.sweep_rect",
            "solid.loft_sections",
            "nurbs.cylinder",
            "nurbs.sphere",
            "nurbs.torus",
            "nurbs.revolve",
            "nurbs.loft",
            "nurbs.sweep1",
            "nurbs.extrude",
            "nurbs.curve_high_degree",
            "nurbs.crv_2view",
            "nurbs.blend_curves",
            "nurbs.rebuild_curve",
            "nurbs.perp_frames",
            "nurbs.sweep2",
            "nurbs.network_srf",
            "nurbs.blend_srf",
            "nurbs.planar_trimmed",
            "nurbs.trim_srf",
            "nurbs.project_curve",
            "nurbs.offset_shell",
            "nurbs.fillet_corner",
            "nurbs.offset_curve",
            "nurbs.iso_curve",
            "curve.project_to_srf",
            "curve.pull_to_srf",
            "curve.extract_isocurve",
            "nurbs.curvature_sample",
            "subd.box",
            "subd.sphere",
            "subd.cylinder",
            "subd.torus",
            "subd.extrude_box",
            "subd.to_nurbs_box",
            "transform.move",
            "transform.rotate_z",
            "transform.rotate_axis",
            "transform.scale",
            "transform.twist",
            "transform.bend",
            "transform.taper",
            "transform.stretch",
            "transform.shear",
            "transform.cage_edit",
            "transform.linear_array",
            "transform.polar_array",
            "transform.merge",
            "transform.mirror",
            "list.range",
            "list.series",
            "list.length",
            "list.get_float",
            "list.remap",
            "list.eval_expr",
            "list.make_vec3",
            "list.curve_divide",
            "list.beams_between",
            "list.copy_to_points",
            "list.loft_curve_list",
            "list.polyline_from_points",
            "list.nurbs_from_points",
            "output.viewport",
            "output.curve_preview",
            "output.nurbs_brep",
            "output.export_step",
            "transform.set_color",
            "panel.shell",
            "panel.quad_grid",
            "panel.diagrid",
            "panel.diagrid_brep",
            "panel.hex_grid",
            "panel.louvers",
            "arch.box_frame",
            "arch.window_bay",
            "arch.fluted_pier",
            "arch.tapered_piloti",
            "arch.wall_openings",
            "arch.stair_flight",
            "arch.extrude_profile",
            "list.array_2d",
            "list.collect_curves",
            "list.collect_curves_dynamic",
            "list.collect_geometry",
            "transform.scale_xyz",
            "solid.chamfer_box",
            "arch.level_stack",
            "transform.color_pattern",
            "transform.orient",
            "material.pbr",
            "solid.boolean_union",
            "solid.boolean_difference",
            "solid.boolean_intersection",
            "solid.slice_plane",
            "solid.fillet_edge",
            "solid.chamfer_edge",
            "solid.shell",
            "solid.boolean_split",
            "solid.ellipsoid",
            "solid.tcone",
            "solid.pyramid",
            "solid.tube",
            "arch.sweep_profile",
            "arch.glass_curtain",
            "block.instance_array",
            "curve.srf_srf_intersect",
            "solid.unroll_srf",
            "curve.nurbs_contour",
            "math.brep_mass_props",
            "solid.brep_split_plane",
            "math.srf_curvature",
            "curve.voronoi_2d",
            "solid.delaunay_mesh",
            "solid.convex_hull_3d",
            "solid.diagrid_frame",
            "solid.waffle_ribs",
            "math.attractor_field",
            "solid.geodesic_dome",
            "curve.hex_grid",
            "solid.spiral_stair",
            "solid.voxel_massing",
            "math.solar_incidence",
            "curve.mesh_short_path",
            "curve.isolines_2d",
            "curve.boolean_2d",
            "curve.offset_2d_miter",
            "math.section_props_2d",
            "curve.shadow_footprint",
            "solid.code_stair_run",
            "list.cull_pattern",
            "list.dispatch",
            "list.shift",
            "list.weave",
            "list.jitter",
            "list.sub_list",
            "math.sun_position",
            "solid.minimal_surface",
            "solid.tensile_membrane",
            "solid.space_frame",
            "solid.louvre_facade",
            "curve.streamlines_2d",
            "curve.medial_axis_2d",
            "math.viewshed_isovist",
            "math.daylight_factor",
            "math.una_reach_gravity",
            "math.una_betweenness",
            "math.una_closeness_straightness",
            "math.una_huff_patronage",
            "solid.commercial_cluster",
            "math.vga_analysis",
            "math.axial_analysis",
            "curve.syntax_agents",
            "solid.commercial_floorplan",
            "solid.heatmap_grid",
            "math.tregenza_sky_dome",
            "math.solar_radiation_grid",
            "math.wind_canyon",
            "math.utci_comfort",
            "solid.solar_courtyard",
            "solid.wind_streamlines",
            "math.egress_dijkstra",
            "math.daylight_depth_check",
            "solid.core_floorplan",
            "solid.parking_layout",
        ] {
            find(&catalog, kind);
        }
    }

    #[test]
    fn catalog_pin_shapes() {
        let catalog = node_catalog();

        let event = find(&catalog, "event.on_build");
        assert_eq!(event.title, "Event BeginBuild");
        assert!(!event.is_pure);
        assert_eq!(event.outputs.len(), 1);
        assert_eq!(event.outputs[0].id, "exec");
        assert_eq!(event.outputs[0].pin_type, PinType::Exec);
        assert_eq!(event.outputs[0].direction, PinDirection::Output);

        let branch = find(&catalog, "flow.branch");
        assert!(!branch.is_pure);
        assert_eq!(
            branch
                .inputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["exec", "condition"]
        );
        assert_eq!(branch.inputs[1].pin_type, PinType::Bool);
        assert_eq!(
            branch
                .outputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["true_exec", "false_exec"]
        );

        let seq = find(&catalog, "flow.sequence");
        assert_eq!(
            seq.outputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["then_0", "then_1", "then_2"]
        );

        let loft = find(&catalog, "solid.loft_tower");
        assert!(loft.is_pure);
        assert_eq!(
            loft.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("curves", PinType::CurveList)
            ]
        );

        let viewport = find(&catalog, "output.viewport");
        assert!(!viewport.is_pure);
        assert_eq!(
            viewport
                .inputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["exec", "geometry", "name", "layer", "r", "g", "b"]
        );
        assert_eq!(viewport.outputs[0].id, "exec");

        let cone = find(&catalog, "solid.cone");
        assert!(cone.is_pure);
        assert_eq!(
            cone.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("radius", PinType::Float, Some(PinValue::Float(4.0))),
                ("height", PinType::Float, Some(PinValue::Float(10.0))),
                ("segments", PinType::Int, Some(PinValue::Int(24))),
                ("base", PinType::Vec3, Some(PinValue::Vec3(Vec3::zero()))),
            ]
        );
        assert_eq!(cone.outputs.len(), 1);
        assert_eq!(cone.outputs[0].pin_type, PinType::Geometry);

        let torus = find(&catalog, "solid.torus");
        assert!(torus.is_pure);
        assert_eq!(
            torus
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(6.0)),
                Some(PinValue::Float(1.8)),
                Some(PinValue::Int(28)),
                Some(PinValue::Int(16)),
                Some(PinValue::Vec3(Vec3::zero())),
            ]
        );

        let plane = find(&catalog, "solid.plane");
        assert!(plane.is_pure);
        assert_eq!(
            plane
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(20.0)),
                Some(PinValue::Float(20.0)),
                Some(PinValue::Vec3(Vec3::zero())),
            ]
        );

        let mirror = find(&catalog, "transform.mirror");
        assert!(mirror.is_pure);
        assert_eq!(
            mirror
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("origin", PinType::Vec3),
                ("normal", PinType::Vec3),
            ]
        );
        assert_eq!(
            mirror.inputs[2].default_value,
            Some(PinValue::Vec3(Vec3::unit_x()))
        );
        assert_eq!(mirror.outputs[0].pin_type, PinType::Geometry);

        let slider = find(&catalog, "input.float_slider");
        assert!(slider.is_pure);
        assert_eq!(slider.outputs[0].pin_type, PinType::Float);

        // List nodes: pure, List category, list-typed pins with spec defaults.
        for kind in [
            "list.range",
            "list.series",
            "list.length",
            "list.get_float",
            "list.remap",
            "list.eval_expr",
            "list.make_vec3",
            "list.curve_divide",
            "list.beams_between",
            "list.copy_to_points",
            "list.loft_curve_list",
            "list.polyline_from_points",
            "list.nurbs_from_points",
            "list.collect_curves",
            "list.collect_curves_dynamic",
            "list.collect_geometry",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.category,
                crate::types::NodeCategory::List,
                "{kind} category"
            );
        }

        let range = find(&catalog, "list.range");
        assert_eq!(
            range
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("start", PinType::Float, Some(PinValue::Float(0.0))),
                ("end", PinType::Float, Some(PinValue::Float(10.0))),
                ("count", PinType::Int, Some(PinValue::Int(5))),
                ("count_is_steps", PinType::Bool, Some(PinValue::Bool(false))),
            ]
        );
        assert_eq!(range.outputs[0].pin_type, PinType::FloatList);

        let eval = find(&catalog, "list.eval_expr");
        assert_eq!(
            eval.inputs[1].default_value,
            Some(PinValue::String("t".to_string()))
        );

        let divide = find(&catalog, "list.curve_divide");
        assert_eq!(
            divide
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("params", PinType::FloatList)
            ]
        );

        let beams = find(&catalog, "list.beams_between");
        assert_eq!(
            beams
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("starts", PinType::Vec3List),
                ("ends", PinType::Vec3List),
                ("width", PinType::Float),
                ("depth", PinType::Float),
            ]
        );

        let loft = find(&catalog, "list.loft_curve_list");
        assert_eq!(loft.inputs[0].pin_type, PinType::CurveList);
        assert_eq!(loft.inputs[1].default_value, Some(PinValue::Bool(true)));

        let collect_curves = find(&catalog, "list.collect_curves");
        assert!(collect_curves.is_pure);
        assert_eq!(collect_curves.inputs.len(), 14);
        assert_eq!(collect_curves.inputs[0].pin_type, PinType::CurveList);
        assert_eq!(collect_curves.inputs[1].pin_type, PinType::CurveList);
        assert_eq!(collect_curves.inputs[2].pin_type, PinType::Curve);
        assert_eq!(collect_curves.inputs[13].id, "c11");
        assert_eq!(
            collect_curves
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![("curves", PinType::CurveList), ("count", PinType::Int)]
        );

        let collect_geometry = find(&catalog, "list.collect_geometry");
        assert!(collect_geometry.is_pure);
        assert_eq!(collect_geometry.inputs.len(), 10);
        assert_eq!(collect_geometry.inputs[0].pin_type, PinType::GeometryList);
        assert_eq!(collect_geometry.inputs[9].id, "merge");
        assert_eq!(
            collect_geometry.inputs[9].default_value,
            Some(PinValue::Bool(true))
        );
        assert_eq!(
            collect_geometry
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("list", PinType::GeometryList),
                ("geometry", PinType::Geometry)
            ]
        );

        let scale_xyz = find(&catalog, "transform.scale_xyz");
        assert!(scale_xyz.is_pure);
        assert_eq!(scale_xyz.category, crate::types::NodeCategory::Transform);
        assert_eq!(
            scale_xyz
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                (
                    "geometry",
                    PinType::Geometry,
                    scale_xyz.inputs[0].default_value.clone()
                ),
                ("sx", PinType::Float, Some(PinValue::Float(1.0))),
                ("sy", PinType::Float, Some(PinValue::Float(1.0))),
                ("sz", PinType::Float, Some(PinValue::Float(1.0))),
                ("center", PinType::Vec3, Some(PinValue::Vec3(Vec3::zero()))),
            ]
        );
        assert_eq!(scale_xyz.outputs.len(), 1);
        assert_eq!(scale_xyz.outputs[0].pin_type, PinType::Geometry);
    }

    #[test]
    fn r6_solid_and_udt_node_shapes() {
        let catalog = node_catalog();

        for kind in [
            "solid.fillet_edge",
            "solid.chamfer_edge",
            "solid.shell",
            "solid.boolean_split",
            "solid.ellipsoid",
            "solid.tcone",
            "solid.pyramid",
            "solid.tube",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.category,
                crate::types::NodeCategory::Solid,
                "{kind} category"
            );
        }
        for kind in [
            "transform.bend",
            "transform.taper",
            "transform.stretch",
            "transform.shear",
            "transform.cage_edit",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.category,
                crate::types::NodeCategory::Transform,
                "{kind} category"
            );
            assert_eq!(node.inputs[0].id, "geometry");
            assert_eq!(node.inputs[0].pin_type, PinType::Geometry);
            assert_eq!(node.outputs.len(), 1, "{kind} outputs");
            assert_eq!(node.outputs[0].pin_type, PinType::Geometry);
        }

        let split = find(&catalog, "solid.boolean_split");
        assert_eq!(
            split
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("outside", PinType::Geometry),
                ("inside", PinType::Geometry)
            ]
        );

        let tube = find(&catalog, "solid.tube");
        assert_eq!(
            tube.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("base", PinType::Vec3),
                ("outer_radius", PinType::Float),
                ("inner_radius", PinType::Float),
                ("height", PinType::Float),
                ("u_steps", PinType::Int),
                ("v_steps", PinType::Int),
            ]
        );

        let cage = find(&catalog, "transform.cage_edit");
        assert_eq!(cage.inputs.len(), 7);
        assert_eq!(cage.inputs[3].default_value, Some(PinValue::Int(1)));
        assert_eq!(cage.inputs[6].id, "displacements");
        assert_eq!(cage.inputs[6].pin_type, PinType::Vec3List);
    }
    #[test]
    fn nurbs_high_order_pin_shapes() {
        let catalog = node_catalog();

        let high_degree = find(&catalog, "nurbs.curve_high_degree");
        assert!(high_degree.is_pure);
        assert_eq!(high_degree.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            high_degree
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points_json", PinType::String),
                ("weights_json", PinType::String),
                ("degree", PinType::Int),
                ("closed", PinType::Bool),
            ]
        );
        assert_eq!(high_degree.inputs[2].default_value, Some(PinValue::Int(3)));
        assert_eq!(
            high_degree.inputs[1].default_value,
            Some(PinValue::String(String::new()))
        );
        assert_eq!(
            high_degree
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("nurbs_curve", PinType::NurbsCurve),
                ("curve", PinType::Curve),
            ]
        );

        for (kind, inputs) in [
            (
                "nurbs.crv_2view",
                vec![
                    ("plan_curve", PinType::Curve),
                    ("elev_curve", PinType::Curve),
                    ("samples", PinType::Int),
                ],
            ),
            (
                "nurbs.rebuild_curve",
                vec![
                    ("curve", PinType::Curve),
                    ("degree", PinType::Int),
                    ("ctrl_count", PinType::Int),
                ],
            ),
            (
                "nurbs.blend_curves",
                vec![
                    ("c0", PinType::Curve),
                    ("c1", PinType::Curve),
                    ("g2", PinType::Bool),
                    ("bulge0", PinType::Float),
                    ("bulge1", PinType::Float),
                ],
            ),
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.inputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                inputs,
                "{kind} inputs"
            );
            assert_eq!(node.outputs.len(), 2, "{kind} outputs");
            assert_eq!(node.outputs[0].pin_type, PinType::NurbsCurve);
            assert_eq!(node.outputs[1].pin_type, PinType::Curve);
        }

        let crv = find(&catalog, "nurbs.crv_2view");
        assert_eq!(crv.inputs[2].default_value, Some(PinValue::Int(48)));
        let rebuild = find(&catalog, "nurbs.rebuild_curve");
        assert_eq!(rebuild.inputs[1].default_value, Some(PinValue::Int(3)));
        assert_eq!(rebuild.inputs[2].default_value, Some(PinValue::Int(16)));
        let blend = find(&catalog, "nurbs.blend_curves");
        assert_eq!(blend.inputs[2].default_value, Some(PinValue::Bool(false)));

        let perp = find(&catalog, "nurbs.perp_frames");
        assert!(perp.is_pure);
        assert_eq!(
            perp.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("tangents", PinType::Vec3List),
                ("normals", PinType::Vec3List),
                ("binormals", PinType::Vec3List),
            ]
        );
        assert_eq!(perp.inputs[1].default_value, Some(PinValue::Int(16)));
    }

    #[test]
    fn nurbs_surface_and_brep_pin_shapes() {
        let catalog = node_catalog();

        for kind in ["nurbs.sweep2", "nurbs.network_srf", "nurbs.blend_srf"] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(node.category, crate::types::NodeCategory::Solid);
            assert_eq!(
                node.outputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                vec![
                    ("surface", PinType::NurbsSurface),
                    ("brep", PinType::Brep),
                    ("geometry", PinType::Geometry),
                ],
                "{kind} outputs"
            );
            assert!(node.inputs.iter().any(|p| p.id == "u_samples"));
            assert!(node.inputs.iter().any(|p| p.id == "v_samples"));
            let thickness = node.inputs.iter().find(|p| p.id == "thickness").unwrap();
            assert_eq!(thickness.pin_type, PinType::Float);
        }

        let sweep2 = find(&catalog, "nurbs.sweep2");
        assert_eq!(
            sweep2
                .inputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "rail1",
                "rail2",
                "profiles",
                "u_samples",
                "v_samples",
                "thickness",
            ]
        );
        assert_eq!(
            sweep2.inputs[2].pin_type,
            PinType::CurveList,
            "profiles is a curve list"
        );
        assert_eq!(sweep2.inputs[5].default_value, Some(PinValue::Float(0.0)));

        let blend_srf = find(&catalog, "nurbs.blend_srf");
        assert_eq!(
            blend_srf
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("srf_a", PinType::Brep),
                ("srf_b", PinType::Brep),
                ("edge_a", PinType::Int),
                ("edge_b", PinType::Int),
                ("bulge", PinType::Float),
                ("g2", PinType::Bool),
                ("u_samples", PinType::Int),
                ("v_samples", PinType::Int),
                ("thickness", PinType::Float),
            ]
        );

        for kind in [
            "nurbs.planar_trimmed",
            "nurbs.trim_srf",
            "nurbs.offset_shell",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.outputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                vec![("brep", PinType::Brep), ("geometry", PinType::Geometry),],
                "{kind} outputs"
            );
        }

        let trim = find(&catalog, "nurbs.trim_srf");
        assert_eq!(trim.inputs[0].id, "surface");
        assert_eq!(trim.inputs[0].pin_type, PinType::Brep);
        assert_eq!(trim.inputs[2].pin_type, PinType::CurveList);
        let shell = find(&catalog, "nurbs.offset_shell");
        assert_eq!(shell.inputs[1].id, "thickness");
        assert_eq!(shell.inputs[1].default_value, Some(PinValue::Float(0.5)));

        let project = find(&catalog, "nurbs.project_curve");
        assert_eq!(project.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            project
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("curve", PinType::Curve),
                ("surface", PinType::Brep),
                ("samples", PinType::Int),
            ]
        );
        assert_eq!(project.outputs[0].pin_type, PinType::NurbsCurve);
        assert_eq!(project.inputs[2].default_value, Some(PinValue::Int(48)));

        // Every upgraded NURBS node now carries a `brep` output pin.
        for kind in [
            "nurbs.cylinder",
            "nurbs.sphere",
            "nurbs.torus",
            "nurbs.revolve",
            "nurbs.loft",
            "nurbs.sweep1",
            "nurbs.extrude",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.outputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                vec![("geometry", PinType::Geometry), ("brep", PinType::Brep),],
                "{kind} outputs"
            );
        }

        let output = find(&catalog, "output.nurbs_brep");
        assert!(!output.is_pure);
        assert_eq!(output.category, crate::types::NodeCategory::Output);
        assert_eq!(
            output
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("exec", PinType::Exec),
                ("brep", PinType::Brep),
                ("name", PinType::String),
                ("layer", PinType::String),
                ("r", PinType::Int),
                ("g", PinType::Int),
                ("b", PinType::Int),
                ("opacity", PinType::Float),
                ("roughness", PinType::Float),
                ("metalness", PinType::Float),
            ]
        );
        assert_eq!(output.outputs[0].pin_type, PinType::Exec);
    }

    #[test]
    fn catalog_serializes_to_json() {
        let catalog = node_catalog();
        let text = serde_json::to_string(&catalog).unwrap();
        let back: Vec<NodeSpec> = serde_json::from_str(&text).unwrap();
        assert_eq!(catalog, back);
    }

    #[test]
    fn q19a_arch_engineering_pin_shapes() {
        let catalog = node_catalog();

        let boolean = find(&catalog, "curve.boolean_2d");
        assert!(boolean.is_pure);
        assert_eq!(boolean.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            boolean
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("curve_a", PinType::Curve),
                ("curve_b", PinType::Curve),
                ("operation", PinType::String),
            ]
        );
        assert_eq!(
            boolean.inputs[2].default_value,
            Some(PinValue::String("union".to_string()))
        );
        assert_eq!(boolean.outputs.len(), 1);
        assert_eq!(boolean.outputs[0].pin_type, PinType::CurveList);

        let offset = find(&catalog, "curve.offset_2d_miter");
        assert!(offset.is_pure);
        assert_eq!(offset.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            offset
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                offset.inputs[0].default_value.clone(),
                Some(PinValue::Float(0.5)),
                Some(PinValue::Float(4.0)),
            ]
        );

        let section = find(&catalog, "math.section_props_2d");
        assert!(section.is_pure);
        assert_eq!(section.category, crate::types::NodeCategory::Math);
        assert_eq!(
            section
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("area", PinType::Float),
                ("perimeter", PinType::Float),
                ("centroid", PinType::Vec3),
                ("ixx", PinType::Float),
                ("iyy", PinType::Float),
                ("section_modulus_x", PinType::Float),
                ("section_modulus_y", PinType::Float),
            ]
        );

        let shadow = find(&catalog, "curve.shadow_footprint");
        assert!(shadow.is_pure);
        assert_eq!(shadow.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            shadow.inputs[1].default_value,
            Some(PinValue::Vec3(Vec3::new(0.5, -0.5, 1.0)))
        );
        assert_eq!(shadow.inputs[2].default_value, Some(PinValue::Float(0.0)));
        assert_eq!(
            shadow
                .outputs
                .iter()
                .map(|p| p.pin_type)
                .collect::<Vec<_>>(),
            vec![PinType::CurveList, PinType::Float]
        );

        let stair = find(&catalog, "solid.code_stair_run");
        assert!(stair.is_pure);
        assert_eq!(stair.category, crate::types::NodeCategory::Solid);
        assert_eq!(
            stair
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(1.2)),
                Some(PinValue::Float(0.17)),
                Some(PinValue::Float(0.29)),
                Some(PinValue::Int(12)),
                Some(PinValue::Float(1.5)),
            ]
        );
        assert_eq!(
            stair
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("blondel", PinType::Float),
                ("compliant", PinType::Bool),
            ]
        );

        // ---- Q-20A solar + list operators ----
        let cull = find(&catalog, "list.cull_pattern");
        assert!(cull.is_pure);
        assert_eq!(cull.category, crate::types::NodeCategory::List);
        assert_eq!(
            cull.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("values", PinType::FloatList),
                ("pattern", PinType::String),
            ]
        );
        assert_eq!(cull.inputs[2].default_value, Some(PinValue::String("1,0".to_string())));
        assert_eq!(
            cull.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("values", PinType::FloatList),
                ("count", PinType::Int),
            ]
        );

        let sun = find(&catalog, "math.sun_position");
        assert!(sun.is_pure);
        assert_eq!(sun.category, crate::types::NodeCategory::Math);
        assert_eq!(
            sun.inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(39.9)),
                Some(PinValue::Int(6)),
                Some(PinValue::Int(21)),
                Some(PinValue::Float(12.0)),
                Some(PinValue::Float(0.0)),
            ]
        );
        assert_eq!(
            sun.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("sun_dir", PinType::Vec3),
                ("azimuth", PinType::Float),
                ("altitude", PinType::Float),
                ("daylight_hours", PinType::Float),
            ]
        );

        for (kind, title) in [
            ("list.dispatch", "Dispatch List"),
            ("list.shift", "Shift List"),
            ("list.weave", "Weave Lists"),
            ("list.jitter", "Jitter List"),
            ("list.sub_list", "SubList / Reverse"),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, crate::types::NodeCategory::List, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
        let weave = find(&catalog, "list.weave");
        assert_eq!(weave.inputs[2].default_value, Some(PinValue::String("0,1".to_string())));
        let jitter = find(&catalog, "list.jitter");
        assert_eq!(jitter.inputs[2].default_value, Some(PinValue::Float(0.5)));
        assert_eq!(jitter.inputs[3].default_value, Some(PinValue::Int(42)));
        let sub = find(&catalog, "list.sub_list");
        assert_eq!(
            sub.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![("points", PinType::Vec3List), ("count", PinType::Int)]
        );
    }

    #[test]
    fn q21a_form_finding_catalog_specs() {
        let catalog = node_catalog();
        for (kind, title, category) in [
            ("solid.minimal_surface", "TPMS Minimal Surface", NodeCategory::Solid),
            ("solid.tensile_membrane", "Tensile Membrane", NodeCategory::Solid),
            ("solid.space_frame", "Space Frame Truss", NodeCategory::Solid),
            ("solid.louvre_facade", "Kinetic Louvre Facade", NodeCategory::Solid),
            ("curve.streamlines_2d", "2D Field Streamlines", NodeCategory::Curve),
            ("curve.medial_axis_2d", "2D Medial Axis Spine", NodeCategory::Curve),
            ("math.viewshed_isovist", "2D Viewshed Isovist", NodeCategory::Math),
            ("math.daylight_factor", "Daylight Sky View Factor", NodeCategory::Math),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }

        let tpms = find(&catalog, "solid.minimal_surface");
        assert_eq!(
            tpms.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("kind", PinType::String, Some(PinValue::String("gyroid".to_string()))),
                ("size", PinType::Float, Some(PinValue::Float(8.0))),
                ("periods", PinType::Float, Some(PinValue::Float(1.5))),
                ("resolution", PinType::Int, Some(PinValue::Int(10))),
                ("iso_level", PinType::Float, Some(PinValue::Float(0.0))),
            ]
        );
        assert_eq!(
            tpms.outputs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["geometry"]
        );

        let membrane = find(&catalog, "solid.tensile_membrane");
        assert_eq!(membrane.inputs.len(), 8);
        assert_eq!(membrane.inputs[4].default_value, Some(PinValue::Float(5.0)));
        assert_eq!(membrane.inputs[6].default_value, Some(PinValue::Float(-0.08)));
        assert_eq!(membrane.inputs[7].default_value, Some(PinValue::Int(40)));

        let louvre = find(&catalog, "solid.louvre_facade");
        assert_eq!(
            louvre.inputs[4].default_value,
            Some(PinValue::Vec3(Vec3::new(0.5, -0.5, 1.0)))
        );
        assert_eq!(louvre.inputs[5].default_value, Some(PinValue::Bool(true)));

        let iso = find(&catalog, "math.viewshed_isovist");
        assert_eq!(
            iso.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("curve", PinType::Curve),
                ("area", PinType::Float),
                ("perimeter", PinType::Float),
                ("compactness", PinType::Float),
            ]
        );

        let daylight = find(&catalog, "math.daylight_factor");
        assert_eq!(
            daylight.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![("values", PinType::FloatList), ("average", PinType::Float)]
        );
    }

    #[test]
    fn q24a_una_space_syntax_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.una_reach_gravity", "UNA Reach & Gravity", NodeCategory::Math),
            ("math.una_betweenness", "UNA Pedestrian Betweenness", NodeCategory::Math),
            ("math.una_closeness_straightness", "UNA Closeness & Straightness", NodeCategory::Math),
            ("math.una_huff_patronage", "UNA Huff Retail Patronage", NodeCategory::Math),
            ("solid.commercial_cluster", "UNA Commercial Cluster", NodeCategory::Solid),
            ("math.vga_analysis", "Space Syntax VGA", NodeCategory::Math),
            ("math.axial_analysis", "Space Syntax Axial Analysis", NodeCategory::Math),
            ("curve.syntax_agents", "Space Syntax Vision Agents", NodeCategory::Curve),
            ("solid.commercial_floorplan", "Space Syntax Commercial Floorplan", NodeCategory::Solid),
            ("solid.heatmap_grid", "Spatial Heatmap Mesh", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q24a_una_space_syntax_pin_shapes_and_defaults() {
        let catalog = node_catalog();
        let reach = find(&catalog, "math.una_reach_gravity");
        assert_eq!(
            reach
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(120.0))),
                ("depth", PinType::Float, Some(PinValue::Float(100.0))),
                ("nx", PinType::Int, Some(PinValue::Int(4))),
                ("ny", PinType::Int, Some(PinValue::Int(4))),
                ("radius", PinType::Float, Some(PinValue::Float(80.0))),
                ("beta", PinType::Float, Some(PinValue::Float(0.01))),
                ("diagonals", PinType::Bool, Some(PinValue::Bool(true))),
            ]
        );
        assert_eq!(
            reach.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("reach", PinType::FloatList),
                ("gravity", PinType::FloatList),
                ("mean_gravity", PinType::Float),
                ("max_reach", PinType::Float),
            ]
        );

        let huff = find(&catalog, "math.una_huff_patronage");
        assert_eq!(huff.inputs[4].id, "anchor_count");
        assert_eq!(huff.inputs[4].default_value, Some(PinValue::Int(3)));
        assert_eq!(
            huff.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("patronage", PinType::FloatList),
                ("anchor_positions", PinType::Vec3List),
                ("total_visits", PinType::Float),
            ]
        );

        let cluster = find(&catalog, "solid.commercial_cluster");
        assert_eq!(cluster.inputs[0].default_value, Some(PinValue::Float(120.0)));
        assert_eq!(cluster.inputs[5].default_value, Some(PinValue::Float(2.2)));
        assert_eq!(
            cluster.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("plazas", PinType::Geometry),
                ("streets", PinType::CurveList),
                ("mean_gravity", PinType::Float),
                ("peak_betweenness", PinType::Float),
                ("achieved_far", PinType::Float),
            ]
        );

        let vga = find(&catalog, "math.vga_analysis");
        assert_eq!(
            vga.inputs[0].default_value,
            Some(PinValue::Vec3(Vec3::new(0.0, 0.0, 0.0)))
        );
        assert_eq!(
            vga.inputs[1].default_value,
            Some(PinValue::Vec3(Vec3::new(40.0, 30.0, 0.0)))
        );
        assert_eq!(
            vga.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("integration", PinType::FloatList),
                ("connectivity", PinType::FloatList),
                ("mean_depth", PinType::FloatList),
                ("intelligibility_r2", PinType::Float),
                ("mean_integration", PinType::Float),
            ]
        );

        let agents = find(&catalog, "curve.syntax_agents");
        assert_eq!(agents.inputs.len(), 8);
        assert_eq!(agents.inputs[5].default_value, Some(PinValue::Int(8)));
        assert_eq!(agents.inputs[6].default_value, Some(PinValue::Int(20)));
        assert_eq!(agents.inputs[7].default_value, Some(PinValue::Int(42)));

        let floorplan = find(&catalog, "solid.commercial_floorplan");
        assert_eq!(floorplan.inputs[3].default_value, Some(PinValue::Float(0.22)));
        assert_eq!(
            floorplan.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("floor", PinType::Geometry),
                ("walls", PinType::CurveList),
                ("corridors", PinType::CurveList),
                ("shop_count", PinType::Int),
                ("mean_integration", PinType::Float),
                ("intelligibility_r2", PinType::Float),
            ]
        );

        let heatmap = find(&catalog, "solid.heatmap_grid");
        assert_eq!(heatmap.inputs[5].default_value, Some(PinValue::Float(0.1)));
        assert_eq!(heatmap.inputs[6].default_value, Some(PinValue::Float(2.5)));
        assert_eq!(
            heatmap.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("min_val", PinType::Float),
                ("max_val", PinType::Float),
            ]
        );
    }

    #[test]
    fn q26a_microclimate_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.tregenza_sky_dome", "Tregenza Sky Dome", NodeCategory::Math),
            ("math.solar_radiation_grid", "Annual Solar Radiation", NodeCategory::Math),
            ("math.wind_canyon", "Urban Wind Canyon", NodeCategory::Math),
            ("math.utci_comfort", "UTCI Thermal Comfort", NodeCategory::Math),
            ("solid.solar_courtyard", "Solar-Optimized Courtyard Block", NodeCategory::Solid),
            ("solid.wind_streamlines", "Urban Wind Streamline Ribbons", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q26a_microclimate_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let dome = find(&catalog, "math.tregenza_sky_dome");
        assert_eq!(
            dome.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("latitude", PinType::Float, Some(PinValue::Float(39.9))),
                ("albedo", PinType::Float, Some(PinValue::Float(0.2))),
                ("cloud_cover", PinType::Float, Some(PinValue::Float(0.25))),
            ]
        );
        assert_eq!(
            dome.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![("patch_radiation", PinType::FloatList), ("annual_ghi", PinType::Float), ("direct_fraction", PinType::Float)]
        );

        let solar = find(&catalog, "math.solar_radiation_grid");
        assert_eq!(solar.inputs[2].default_value, Some(PinValue::Int(12)));
        assert_eq!(solar.inputs[5].pin_type, PinType::GeometryList);
        assert_eq!(
            solar.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("radiation_kwh", PinType::FloatList),
                ("mean_kwh", PinType::Float),
                ("max_kwh", PinType::Float),
                ("shaded_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let wind = find(&catalog, "math.wind_canyon");
        assert_eq!(wind.inputs[4].default_value, Some(PinValue::Float(4.5)));
        assert_eq!(wind.inputs[5].default_value, Some(PinValue::Float(315.0)));
        assert_eq!(wind.inputs[6].pin_type, PinType::GeometryList);
        assert_eq!(
            wind.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("wind_speeds", PinType::FloatList),
                ("mean_speed", PinType::Float),
                ("venturi_peak", PinType::Float),
                ("comfort_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
                ("exterior_mask", PinType::FloatList),
                ("eligible_cells", PinType::Int),
                ("excluded_cells", PinType::Int),
                ("qualifying_cells", PinType::Int),
                ("has_exterior", PinType::Bool),
            ]
        );

        let utci = find(&catalog, "math.utci_comfort");
        assert_eq!(
            utci.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("air_temp_c", PinType::Float, Some(PinValue::Float(28.0))),
                ("rel_humidity", PinType::Float, Some(PinValue::Float(55.0))),
                ("wind_speeds", PinType::FloatList, Some(PinValue::FloatList(Vec::new()))),
                ("radiation_kwh", PinType::FloatList, Some(PinValue::FloatList(Vec::new()))),
            ]
        );
        assert_eq!(
            utci.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![("utci_values", PinType::FloatList), ("mean_utci", PinType::Float), ("comfortable_ratio", PinType::Float)]
        );

        let courtyard = find(&catalog, "solid.solar_courtyard");
        assert_eq!(courtyard.inputs[2].default_value, Some(PinValue::Float(2.6)));
        assert_eq!(courtyard.inputs[4].default_value, Some(PinValue::Float(0.45)));
        assert_eq!(
            courtyard.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("achieved_far", PinType::Float),
                ("courtyard_sun_hours", PinType::Float),
                ("pv_yield_mwh", PinType::Float),
            ]
        );

        let streamlines = find(&catalog, "solid.wind_streamlines");
        assert_eq!(streamlines.inputs[4].default_value, Some(PinValue::Int(9)));
        assert_eq!(streamlines.inputs[5].pin_type, PinType::GeometryList);
        assert_eq!(
            streamlines.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![("geometry", PinType::Geometry), ("curves", PinType::CurveList)]
        );
    }

    #[test]
    fn q27a_building_code_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.egress_dijkstra", "Fire Egress Travel Distance", NodeCategory::Math),
            ("math.daylight_depth_check", "Perimeter Daylight Zone", NodeCategory::Math),
            ("solid.core_floorplan", "High-Rise Core & Leasing Floorplan", NodeCategory::Solid),
            ("solid.parking_layout", "Automated Underground Parking Layout", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q27a_building_code_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let egress = find(&catalog, "math.egress_dijkstra");
        assert_eq!(
            egress.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(48.0))),
                ("depth", PinType::Float, Some(PinValue::Float(36.0))),
                ("cols", PinType::Int, Some(PinValue::Int(16))),
                ("rows", PinType::Int, Some(PinValue::Int(12))),
                ("sprinklered", PinType::Bool, Some(PinValue::Bool(true))),
                ("obstacles", PinType::GeometryList, Some(PinValue::GeometryList(Vec::new()))),
            ]
        );
        assert_eq!(
            egress.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("distances_m", PinType::FloatList),
                ("max_travel_m", PinType::Float),
                ("ibc_compliant", PinType::Bool),
                ("heatmap", PinType::Geometry),
            ]
        );

        let daylight = find(&catalog, "math.daylight_depth_check");
        assert_eq!(daylight.inputs[4].default_value, Some(PinValue::Float(4.0)));
        assert_eq!(daylight.inputs[4].id, "floor_height");
        assert_eq!(daylight.inputs[5].pin_type, PinType::GeometryList);
        assert_eq!(
            daylight.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("depths_m", PinType::FloatList),
                ("mean_depth_m", PinType::Float),
                ("daylit_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let core = find(&catalog, "solid.core_floorplan");
        assert_eq!(
            core.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(48.0))),
                ("depth", PinType::Float, Some(PinValue::Float(36.0))),
                ("floors", PinType::Int, Some(PinValue::Int(24))),
                ("floor_height", PinType::Float, Some(PinValue::Float(4.0))),
                ("lease_bays", PinType::Int, Some(PinValue::Int(8))),
            ]
        );
        assert_eq!(
            core.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("corridors", PinType::CurveList),
                ("core_efficiency", PinType::Float),
                ("max_egress_m", PinType::Float),
                ("daylit_ratio", PinType::Float),
            ]
        );

        let parking = find(&catalog, "solid.parking_layout");
        assert_eq!(parking.inputs[0].default_value, Some(PinValue::Float(72.0)));
        assert_eq!(parking.inputs[1].default_value, Some(PinValue::Float(54.0)));
        assert_eq!(parking.inputs[4].default_value, Some(PinValue::Float(6.0)));
        assert_eq!(
            parking.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("aisles", PinType::CurveList),
                ("stall_count", PinType::Int),
                ("area_per_stall", PinType::Float),
            ]
        );
    }

    #[test]
    fn q28a_structural_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.truss_fea_3d", "3D Truss Linear FEA", NodeCategory::Math),
            ("math.thrust_network_vault", "ETH Thrust Network Vault", NodeCategory::Math),
            ("math.embodied_carbon_lca", "Embodied Carbon LCA (A1-A3)", NodeCategory::Math),
            ("solid.funicular_vault_shell", "Funicular Compression Vault", NodeCategory::Solid),
            ("solid.timber_gridshell", "Parametric Timber Gridshell", NodeCategory::Solid),
            ("solid.topo_opt_cantilever", "SIMP Topology Optimization", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q28a_structural_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let truss = find(&catalog, "math.truss_fea_3d");
        assert_eq!(
            truss.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span", PinType::Float, Some(PinValue::Float(24.0))),
                ("width", PinType::Float, Some(PinValue::Float(4.0))),
                ("depth", PinType::Float, Some(PinValue::Float(2.4))),
                ("bays", PinType::Int, Some(PinValue::Int(8))),
                ("load_kn", PinType::Float, Some(PinValue::Float(120.0))),
                ("material_code", PinType::Int, Some(PinValue::Int(0))),
            ]
        );
        assert_eq!(
            truss.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("member_forces_kn", PinType::FloatList),
                ("max_deflection_mm", PinType::Float),
                ("deflection_ratio", PinType::Float),
                ("max_utilization", PinType::Float),
                ("total_mass_kg", PinType::Float),
                ("embodied_carbon_kg", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let thrust = find(&catalog, "math.thrust_network_vault");
        assert_eq!(thrust.inputs[2].default_value, Some(PinValue::Int(12)));
        assert_eq!(thrust.inputs[4].default_value, Some(PinValue::Float(6.0)));
        assert_eq!(thrust.inputs[5].default_value, Some(PinValue::Float(18.0)));
        assert_eq!(
            thrust.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("heights_m", PinType::FloatList),
                ("crown_height_m", PinType::Float),
                ("horizontal_thrust_kn", PinType::Float),
                ("max_compression_mpa", PinType::Float),
                ("shell_volume_m3", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let carbon = find(&catalog, "math.embodied_carbon_lca");
        assert_eq!(carbon.inputs[0].default_value, Some(PinValue::Float(4800.0)));
        assert_eq!(carbon.inputs[1].default_value, Some(PinValue::Int(6)));
        assert_eq!(carbon.inputs[2].default_value, Some(PinValue::Float(9.0)));
        assert_eq!(carbon.inputs[3].default_value, Some(PinValue::Int(0)));
        assert_eq!(
            carbon.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("carbon_intensity_kg_m2", PinType::Float),
                ("total_co2e_tonnes", PinType::Float),
                ("timber_vs_rc_savings_pct", PinType::Float),
                ("riba_2030_compliant", PinType::Float),
                ("comparison_kg_m2", PinType::FloatList),
            ]
        );

        let vault = find(&catalog, "solid.funicular_vault_shell");
        assert_eq!(
            vault.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_x", PinType::Float, Some(PinValue::Float(28.0))),
                ("span_y", PinType::Float, Some(PinValue::Float(24.0))),
                ("nx", PinType::Int, Some(PinValue::Int(14))),
                ("ny", PinType::Int, Some(PinValue::Int(12))),
                ("load_kn_m2", PinType::Float, Some(PinValue::Float(6.5))),
                ("force_density", PinType::Float, Some(PinValue::Float(16.0))),
                ("oculus_ratio", PinType::Float, Some(PinValue::Float(0.18))),
            ]
        );
        assert_eq!(
            vault.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("ribs", PinType::CurveList),
                ("crown_height_m", PinType::Float),
                ("horizontal_thrust_kn", PinType::Float),
                ("embodied_carbon_kg", PinType::Float),
            ]
        );

        let gridshell = find(&catalog, "solid.timber_gridshell");
        assert_eq!(gridshell.inputs[2].default_value, Some(PinValue::Float(6.5)));
        assert_eq!(gridshell.inputs[3].default_value, Some(PinValue::Int(10)));
        assert_eq!(gridshell.inputs[4].default_value, Some(PinValue::Int(8)));
        assert_eq!(gridshell.inputs[5].default_value, Some(PinValue::Float(0.24)));
        assert_eq!(
            gridshell.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("lamellas", PinType::CurveList),
                ("max_deflection_mm", PinType::Float),
                ("timber_volume_m3", PinType::Float),
                ("embodied_carbon_kg", PinType::Float),
            ]
        );

        let topo = find(&catalog, "solid.topo_opt_cantilever");
        assert_eq!(
            topo.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(18.0))),
                ("height", PinType::Float, Some(PinValue::Float(6.0))),
                ("thickness", PinType::Float, Some(PinValue::Float(1.2))),
                ("nx", PinType::Int, Some(PinValue::Int(18))),
                ("ny", PinType::Int, Some(PinValue::Int(6))),
                ("volume_fraction", PinType::Float, Some(PinValue::Float(0.45))),
            ]
        );
        assert_eq!(
            topo.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("compliance_ratio", PinType::Float),
                ("achieved_volume_fraction", PinType::Float),
                ("mass_reduction_pct", PinType::Float),
            ]
        );
    }

    #[test]
    fn q29a_acoustics_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.sabine_eyring_rt60", "Sabine & Eyring RT60", NodeCategory::Math),
            ("math.auditorium_raytrace", "Auditorium Image-Source Raytrace", NodeCategory::Math),
            ("solid.concert_hall_shell", "Parametric Concert Hall Shell", NodeCategory::Solid),
            ("solid.acoustic_canopy_array", "Acoustic Reflector Canopy Array", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q29a_acoustics_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let rt60 = find(&catalog, "math.sabine_eyring_rt60");
        assert_eq!(
            rt60.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("volume_m3", PinType::Float, Some(PinValue::Float(15000.0))),
                ("surface_area_m2", PinType::Float, Some(PinValue::Float(4200.0))),
                ("mean_absorption", PinType::Float, Some(PinValue::Float(0.22))),
                ("audience_count", PinType::Int, Some(PinValue::Int(1200))),
                ("hall_type_code", PinType::Int, Some(PinValue::Int(0))),
            ]
        );
        assert_eq!(
            rt60.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("rt60_sabine_s", PinType::Float),
                ("rt60_eyring_s", PinType::Float),
                ("band_rt60_s", PinType::FloatList),
                ("optimal_deviation_s", PinType::Float),
                ("iso3382_compliant", PinType::Float),
            ]
        );

        let raytrace = find(&catalog, "math.auditorium_raytrace");
        assert_eq!(
            raytrace.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(42.0))),
                ("width", PinType::Float, Some(PinValue::Float(26.0))),
                ("height", PinType::Float, Some(PinValue::Float(16.0))),
                ("cols", PinType::Int, Some(PinValue::Int(14))),
                ("rows", PinType::Int, Some(PinValue::Int(10))),
                ("canopy_tilt_deg", PinType::Float, Some(PinValue::Float(12.0))),
            ]
        );
        assert_eq!(
            raytrace.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("clarity_c80_db", PinType::FloatList),
                ("mean_c80_db", PinType::Float),
                ("mean_sti", PinType::Float),
                ("early_energy_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
                ("rays", PinType::CurveList),
            ]
        );

        let hall = find(&catalog, "solid.concert_hall_shell");
        assert_eq!(
            hall.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(44.0))),
                ("width", PinType::Float, Some(PinValue::Float(26.0))),
                ("height", PinType::Float, Some(PinValue::Float(16.0))),
                ("rake_deg", PinType::Float, Some(PinValue::Float(10.0))),
                ("canopy_panels", PinType::Int, Some(PinValue::Int(7))),
                ("canopy_tilt_deg", PinType::Float, Some(PinValue::Float(12.0))),
            ]
        );
        assert_eq!(
            hall.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("rays", PinType::CurveList),
                ("rt60_eyring_s", PinType::Float),
                ("mean_c80_db", PinType::Float),
                ("mean_sti", PinType::Float),
                ("seat_count", PinType::Int),
            ]
        );

        let canopy = find(&catalog, "solid.acoustic_canopy_array");
        assert_eq!(
            canopy.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_x", PinType::Float, Some(PinValue::Float(22.0))),
                ("span_y", PinType::Float, Some(PinValue::Float(18.0))),
                ("mount_height", PinType::Float, Some(PinValue::Float(11.5))),
                ("panel_rows", PinType::Int, Some(PinValue::Int(5))),
                ("panel_cols", PinType::Int, Some(PinValue::Int(4))),
                ("target_focus_y", PinType::Float, Some(PinValue::Float(26.0))),
            ]
        );
        assert_eq!(
            canopy.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("rays", PinType::CurveList),
                ("coverage_uniformity", PinType::Float),
                ("mean_gain_db", PinType::Float),
            ]
        );
    }

    #[test]
    fn q30a_urban15_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.isochrone_walkshed", "15-Min Walkshed Isochrone", NodeCategory::Math),
            ("math.land_use_entropy", "Shannon Land-Use Diversity & 15-Min Score", NodeCategory::Math),
            ("solid.tod_district_masterplan", "TOD 15-Minute District Masterplan", NodeCategory::Solid),
            ("solid.transit_corridor_blocks", "Transit Corridor Urban Blocks", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q30a_urban15_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let walkshed = find(&catalog, "math.isochrone_walkshed");
        assert_eq!(
            walkshed.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(600.0))),
                ("depth", PinType::Float, Some(PinValue::Float(480.0))),
                ("cols", PinType::Int, Some(PinValue::Int(16))),
                ("rows", PinType::Int, Some(PinValue::Int(12))),
                ("walk_speed_mps", PinType::Float, Some(PinValue::Float(1.35))),
                ("transit_stops", PinType::Int, Some(PinValue::Int(2))),
            ]
        );
        assert_eq!(
            walkshed.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("walk_time_min", PinType::FloatList),
                ("pct_within_5min", PinType::Float),
                ("pct_within_10min", PinType::Float),
                ("pct_within_15min", PinType::Float),
                ("mean_walk_min", PinType::Float),
                ("heatmap", PinType::Geometry),
                ("contours", PinType::CurveList),
            ]
        );

        let entropy = find(&catalog, "math.land_use_entropy");
        assert_eq!(
            entropy.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("residential_gfa", PinType::Float, Some(PinValue::Float(45000.0))),
                ("commercial_gfa", PinType::Float, Some(PinValue::Float(18000.0))),
                ("office_gfa", PinType::Float, Some(PinValue::Float(24000.0))),
                ("civic_gfa", PinType::Float, Some(PinValue::Float(9000.0))),
                ("park_area_m2", PinType::Float, Some(PinValue::Float(16000.0))),
                ("site_area_m2", PinType::Float, Some(PinValue::Float(120000.0))),
            ]
        );
        assert_eq!(
            entropy.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("shannon_entropy", PinType::Float),
                ("jobs_housing_ratio", PinType::Float),
                ("net_far", PinType::Float),
                ("green_per_capita_m2", PinType::Float),
                ("city15_score", PinType::Float),
            ]
        );

        let tod = find(&catalog, "solid.tod_district_masterplan");
        assert_eq!(
            tod.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("site_w", PinType::Float, Some(PinValue::Float(360.0))),
                ("site_d", PinType::Float, Some(PinValue::Float(280.0))),
                ("target_far", PinType::Float, Some(PinValue::Float(3.2))),
                ("grid_cols", PinType::Int, Some(PinValue::Int(6))),
                ("grid_rows", PinType::Int, Some(PinValue::Int(4))),
                ("park_ratio", PinType::Float, Some(PinValue::Float(0.22))),
            ]
        );
        assert_eq!(
            tod.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("greenways", PinType::CurveList),
                ("achieved_far", PinType::Float),
                ("city15_score", PinType::Float),
                ("pct_within_10min", PinType::Float),
                ("total_gfa_m2", PinType::Float),
            ]
        );

        let corridor = find(&catalog, "solid.transit_corridor_blocks");
        assert_eq!(
            corridor.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("corridor_length", PinType::Float, Some(PinValue::Float(320.0))),
                ("corridor_width", PinType::Float, Some(PinValue::Float(140.0))),
                ("station_spacing", PinType::Float, Some(PinValue::Float(160.0))),
                ("max_floors", PinType::Int, Some(PinValue::Int(18))),
                ("street_width", PinType::Float, Some(PinValue::Float(24.0))),
            ]
        );
        assert_eq!(
            corridor.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("corridor_axis", PinType::CurveList),
                ("mean_walk_min", PinType::Float),
                ("total_gfa_m2", PinType::Float),
                ("station_count", PinType::Int),
            ]
        );
    }

    #[test]
    fn q31a_adaptive_facade_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.adaptive_shading_solar", "Adaptive Facade Solar Shading", NodeCategory::Math),
            ("math.robotic_timber_toolpath", "6-Axis Robotic Timber CNC Toolpath", NodeCategory::Math),
            ("solid.kinetic_origami_facade", "Responsive Kinetic Origami Facade", NodeCategory::Solid),
            ("solid.robotic_timber_pavilion", "Robotic Segmented Timber Pavilion", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q31a_adaptive_facade_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let shading = find(&catalog, "math.adaptive_shading_solar");
        assert_eq!(
            shading.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("facade_w", PinType::Float, Some(PinValue::Float(48.0))),
                ("facade_h", PinType::Float, Some(PinValue::Float(36.0))),
                ("cols", PinType::Int, Some(PinValue::Int(12))),
                ("rows", PinType::Int, Some(PinValue::Int(9))),
                ("sun_alt_deg", PinType::Float, Some(PinValue::Float(42.0))),
                ("sun_az_deg", PinType::Float, Some(PinValue::Float(150.0))),
                ("target_lux", PinType::Float, Some(PinValue::Float(500.0))),
            ]
        );
        assert_eq!(
            shading.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("louver_angles_deg", PinType::FloatList),
                ("unshaded_shgc_kw", PinType::Float),
                ("shaded_shgc_kw", PinType::Float),
                ("cooling_savings_pct", PinType::Float),
                ("daylight_autonomy_pct", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let toolpath = find(&catalog, "math.robotic_timber_toolpath");
        assert_eq!(
            toolpath.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_m", PinType::Float, Some(PinValue::Float(18.0))),
                ("bay_count", PinType::Int, Some(PinValue::Int(8))),
                ("beam_depth", PinType::Float, Some(PinValue::Float(0.32))),
                ("kerf_mm", PinType::Float, Some(PinValue::Float(4.5))),
                ("feed_rate_mm_s", PinType::Float, Some(PinValue::Float(65.0))),
            ]
        );
        assert_eq!(
            toolpath.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("joint_count", PinType::Int),
                ("total_cut_length_m", PinType::Float),
                ("cycle_time_min", PinType::Float),
                ("waste_ratio_pct", PinType::Float),
                ("toolpaths", PinType::CurveList),
            ]
        );

        let kinetic = find(&catalog, "solid.kinetic_origami_facade");
        assert_eq!(
            kinetic.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("facade_w", PinType::Float, Some(PinValue::Float(42.0))),
                ("facade_h", PinType::Float, Some(PinValue::Float(28.0))),
                ("cols", PinType::Int, Some(PinValue::Int(10))),
                ("rows", PinType::Int, Some(PinValue::Int(7))),
                ("sun_alt_deg", PinType::Float, Some(PinValue::Float(38.0))),
                ("sun_az_deg", PinType::Float, Some(PinValue::Float(145.0))),
            ]
        );
        assert_eq!(
            kinetic.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("sun_rays", PinType::CurveList),
                ("cooling_savings_pct", PinType::Float),
                ("mean_aperture_ratio", PinType::Float),
                ("panel_count", PinType::Int),
            ]
        );

        let pavilion = find(&catalog, "solid.robotic_timber_pavilion");
        assert_eq!(
            pavilion.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_x", PinType::Float, Some(PinValue::Float(22.0))),
                ("span_y", PinType::Float, Some(PinValue::Float(16.0))),
                ("rise", PinType::Float, Some(PinValue::Float(5.8))),
                ("rings", PinType::Int, Some(PinValue::Int(4))),
                ("sectors", PinType::Int, Some(PinValue::Int(12))),
            ]
        );
        assert_eq!(
            pavilion.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("toolpaths", PinType::CurveList),
                ("cassette_count", PinType::Int),
                ("total_cut_length_m", PinType::Float),
                ("timber_volume_m3", PinType::Float),
            ]
        );
    }

    #[test]
    fn q32a_crowd_pedsim_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.social_force_crowd", "Helbing Social Force Crowd", NodeCategory::Math),
            ("math.fruin_los_audit", "Fruin LOS & NFPA 130 Audit", NodeCategory::Math),
            ("solid.transit_concourse_hub", "Transit Concourse Crowd Hub", NodeCategory::Solid),
            ("solid.stadium_vomitory_bowl", "Stadium Vomitory Egress Bowl", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q32a_crowd_pedsim_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let crowd = find(&catalog, "math.social_force_crowd");
        assert_eq!(
            crowd.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("hall_w", PinType::Float, Some(PinValue::Float(40.0))),
                ("hall_d", PinType::Float, Some(PinValue::Float(24.0))),
                ("agent_count", PinType::Int, Some(PinValue::Int(60))),
                ("exit_width", PinType::Float, Some(PinValue::Float(4.0))),
                ("steps", PinType::Int, Some(PinValue::Int(50))),
            ]
        );
        assert_eq!(
            crowd.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("peak_density_p_m2", PinType::Float),
                ("mean_speed_mps", PinType::Float),
                ("evacuation_time_s", PinType::Float),
                ("fruin_los_grade", PinType::Int),
                ("heatmap", PinType::Geometry),
                ("trajectories", PinType::CurveList),
            ]
        );

        let fruin = find(&catalog, "math.fruin_los_audit");
        assert_eq!(
            fruin.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("occupants", PinType::Int, Some(PinValue::Int(1800))),
                ("corridor_width_m", PinType::Float, Some(PinValue::Float(6.0))),
                ("exit_count", PinType::Int, Some(PinValue::Int(4))),
                ("exit_width_m", PinType::Float, Some(PinValue::Float(2.2))),
                ("concourse_area_m2", PinType::Float, Some(PinValue::Float(2400.0))),
            ]
        );
        assert_eq!(
            fruin.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("density_p_m2", PinType::Float),
                ("specific_flow_p_m_min", PinType::Float),
                ("clearance_time_min", PinType::Float),
                ("fruin_los_code", PinType::Int),
                ("nfpa130_compliant", PinType::Float),
            ]
        );

        let concourse = find(&catalog, "solid.transit_concourse_hub");
        assert_eq!(
            concourse.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(64.0))),
                ("width", PinType::Float, Some(PinValue::Float(32.0))),
                ("height", PinType::Float, Some(PinValue::Float(12.0))),
                ("gate_count", PinType::Int, Some(PinValue::Int(6))),
                ("agent_count", PinType::Int, Some(PinValue::Int(72))),
            ]
        );
        assert_eq!(
            concourse.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("trajectories", PinType::CurveList),
                ("peak_density_p_m2", PinType::Float),
                ("evacuation_time_s", PinType::Float),
                ("fruin_los_grade", PinType::Int),
            ]
        );

        let stadium = find(&catalog, "solid.stadium_vomitory_bowl");
        assert_eq!(
            stadium.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("outer_radius", PinType::Float, Some(PinValue::Float(48.0))),
                ("inner_radius", PinType::Float, Some(PinValue::Float(24.0))),
                ("tiers", PinType::Int, Some(PinValue::Int(10))),
                ("vomitories", PinType::Int, Some(PinValue::Int(8))),
                ("occupants", PinType::Int, Some(PinValue::Int(6000))),
            ]
        );
        assert_eq!(
            stadium.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("flow_paths", PinType::CurveList),
                ("clearance_time_min", PinType::Float),
                ("peak_density_p_m2", PinType::Float),
                ("seat_count", PinType::Int),
            ]
        );
    }
}
