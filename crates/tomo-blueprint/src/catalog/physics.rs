use super::*;
use PinType::{
    Float, FloatList, FloatTree, Int, PhysicsGoals, String as Text, Vec3 as Vector, Vec3List,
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
        spec("physics.merge_goals", "Merge Physics Goals", Math, true,
            "Combine goal lists A–D in order. Leave unused sockets empty or chain merges for additional lists.",
            ["a", "b", "c", "d"].into_iter().map(|id| input(id, PhysicsGoals, empty_goals())).collect(),
            vec![output("goals", PhysicsGoals, empty_goals())]),
        spec("physics.solve", "Form-Finding Solver", Math, true,
            "Relax the point network with the combined goals. Connect Points to a curve, mesh or native member node for preview. Outputs include a relative force residual, distance error in model units and angle error in radians. Iteration limit returns a finite intermediate result, not a structural certificate.",
            vec![input("points", Vec3List, empty_vec3_list()), input("goals", PhysicsGoals, empty_goals()),
                input("max_iterations", Int, i(300)), input("force_tolerance", Float, f(1e-6))],
            vec![output("points", Vec3List, empty_vec3_list()), output("status", Text, s("equilibrium")),
                output("iterations", Int, i(0)), output("max_free_force", Float, f(0.)),
                output("max_distance_error", Float, f(0.)), output("max_angle_error", Float, f(0.))]),
    ]
}
