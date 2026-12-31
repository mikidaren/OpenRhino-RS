use super::*;
use PinType::{
    Float, FloatList, FloatTree, Int, PhysicsGoals, Plane as PlaneInput, String as Text,
    Vec3 as Vector, Vec3List,
};

fn empty_goals() -> Option<PinValue> {
    Some(PinValue::PhysicsGoals(Vec::new()))
}

pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::Math;
    vec![
        spec("physics.anchor", "Anchor Points", Math, true,
            "Pin zero-based particle indices in place. Leave Targets empty to use their original locations; otherwise supply one target per index.",
            vec![input("indices", FloatList, empty_float_list()), input("targets", Vec3List, empty_vec3_list())],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.spring", "Length Springs", Math, true,
            "Connect paired A and B particle indices by elastic lengths. Leave Rest Lengths empty to use starting distances, supply one common distance or one per pair. Lengths use model units.",
            vec![input("a", FloatList, empty_float_list()), input("b", FloatList, empty_float_list()),
                input("rest_lengths", FloatList, empty_float_list()), input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.clamp_length", "Clamp Length", Math, true,
            "Apply an elastic correction only outside the length interval. Leave Min Lengths empty for tension-only with an upper bound, or Max Lengths empty for compression-only with a lower bound. One number broadcasts; otherwise provide one per paired index. Bounds are model units.",
            vec![input("a", FloatList, empty_float_list()), input("b", FloatList, empty_float_list()),
                input("min_lengths", FloatList, empty_float_list()), input("max_lengths", FloatList, empty_float_list()),
                input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.equalize_lengths", "Equalize Lengths", Math, true,
            "Relax paired member lengths toward their current group mean. The mean can change under other goals. Connect several groups through Merge Physics Goals to equalize independent groups.",
            vec![input("a", FloatList, empty_float_list()), input("b", FloatList, empty_float_list()), input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.load", "Point Loads", Math, true,
            "Apply the same constant force vector to each zero-based particle index. Negative Z pulls downward. Force and stiffness are relative form-finding parameters.",
            vec![input("indices", FloatList, empty_float_list()), input("force", Vector, v(0., 0., -1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.angle", "Angle Goals", Math, true,
            "Keep the angle A–Pivot–B. Supply equal-sized index lists; Rest Angles are radians, empty for starting angles or one value to share across all triplets.",
            vec![input("a", FloatList, empty_float_list()), input("pivot", FloatList, empty_float_list()),
                input("b", FloatList, empty_float_list()), input("rest_angles", FloatList, empty_float_list()),
                input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.planarize", "Planarize Panels", Math, true,
            "Flatten each index group toward its own best-fit plane. Use Indices for one panel or supply one panel per Groups tree branch.",
            vec![input("indices", FloatList, empty_float_list()), input("groups", FloatTree, Some(PinValue::FloatTree(Vec::new()))),
                input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.on_plane", "On Plane", Math, true,
            "Guide the selected particles onto an authored plane in world coordinates. Motion along the plane is free.",
            vec![input("indices", FloatList, empty_float_list()),
                input("plane", PlaneInput, Some(PinValue::Plane(tomo_geom::Plane::xy()))),
                input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.direction_angle", "Direction Angle", Math, true,
            "Set the angle between separate oriented segments A→B and C→D. Use 0 radians for parallel in the same direction and π/2 for perpendicular. Empty Rest Angles preserves the initial angle.",
            oriented_inputs(),
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.hinge", "Hinge Fold", Math, true,
            "Set the signed fold angle around the shared edge A→B. C and D are the opposite vertices of panels ABC and BAD. Use radians in [−π, π]; leave Rest Angles empty to keep each original fold.",
            oriented_inputs(),
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.sphere_collision", "Sphere Collision", Math, true,
            "Repel overlapping particle spheres. Enter one common radius or one per index, in model units. Soft contact can retain some penetration under other loads; inspect Max Penetration on the solver.",
            vec![input("indices", FloatList, empty_float_list()),
                input("radii", FloatList, Some(PinValue::FloatList(vec![0.5]))),
                input("stiffness", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.area_tension", "Area Tension", Math, true,
            "Pull triangular or quadrilateral mesh faces toward smaller area. Face branches contain three or four zero-based particle indices; quads split along the first-to-third diagonal. Fix boundaries and combine with loads or springs for a membrane study.",
            vec![input("faces", FloatTree, Some(PinValue::FloatTree(Vec::new()))), input("tension", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.pressure", "Mesh Pressure", Math, true,
            "Apply signed pressure to a closed, consistently wound triangle or quad mesh. Quads split along the first-to-third diagonal, including nonplanar quads. Positive pressure expands, negative contracts. Combine with anchors and springs or area tension; this is form finding, not structural certification.",
            vec![input("faces", FloatTree, Some(PinValue::FloatTree(Vec::new()))), input("pressure", Float, f(1.))],
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.merge_goals", "Merge Physics Goals", Math, true,
            "Combine goal lists A–D in order. Leave unused sockets empty or chain merges for additional lists.",
            ["a", "b", "c", "d"].into_iter().map(|id| input(id, PhysicsGoals, empty_goals())).collect(),
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.solve", "Form-Finding Solver", Math, true,
            "Relax the point network with the combined goals. Connect Points to a curve, mesh or native member node for preview. Outputs include a relative force residual, distance and penetration errors in model units and angle error in radians. Iteration limit returns a finite intermediate result, not a structural certificate.",
            vec![input("points", Vec3List, empty_vec3_list()), input("goals", PhysicsGoals, empty_goals()),
                input("max_iterations", Int, i(300)), input("force_tolerance", Float, f(1e-6))],
            vec![output("points", Vec3List, empty_vec3_list()), output("status", Text, s("equilibrium")),
                output("iterations", Int, i(0)), output("max_free_force", Float, f(0.)),
                output("max_distance_error", Float, f(0.)), output("max_angle_error", Float, f(0.)),
                output("max_penetration", Float, f(0.))]),
    ]
}

fn oriented_inputs() -> Vec<PinDef> {
    let mut pins: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|id| input(id, FloatList, empty_float_list()))
        .collect();
    pins.push(input("rest_angles", FloatList, empty_float_list()));
    pins.push(input("stiffness", Float, f(1.)));
    pins
}
