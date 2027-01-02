use super::*;

pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::Solid;
    use PinType::*;
    let edge = || Some(PinValue::EdgeRefs(Vec::new()));
    let face = || Some(PinValue::FaceRefs(Vec::new()));
    let vertex = || Some(PinValue::VertexRefs(Vec::new()));
    let geometry = || input("geometry", Geometry, empty_geometry());
    let result = || vec![output("geometry", Geometry, empty_geometry())];
    vec![
        spec("solid.join_sheets", "Join/Sew (Native)", Solid, true,
            "Sew 2–64 connected native bounded faces along exact common straight edge intervals, including authored partial shared boundaries. Open shells remain open. Require Closed (CreateSolid) returns a closed solid or reports the actual naked boundary edges. Use Cap Holes separately for planar openings.",
            vec![geometry(), input("require_closed", Bool, b(false))], result()),
        spec("solid.boolean_many", "Boolean Many (Native)", Solid, true,
            "Atomic native Boolean across an ordered list of 2–16 closed B-Reps. Difference subtracts every later member from the first; intersection uses every member. Disconnected union results remain separate. Preview is read-only; Bake publishes all results.",
            vec![geometry(), input("operation", String, s("union"))], result()),
        spec("solid.boolean_sets", "Boolean Sets (Native)", Solid, true,
            "Atomic native Boolean between target A and tool B sets (one or more closed B-Reps each, up to 16 total). Split returns every partition, not cutters. Difference and intersection keep genuine results only. Preview is read-only; Bake publishes all results.",
            vec![input("a", Geometry, empty_geometry()), input("b", Geometry, empty_geometry()), input("operation", String, s("difference"))], result()),
        spec("brep.deconstruct_topology", "Deconstruct B-Rep Topology", Solid, true,
            "Read current native edges, faces and vertices for each source member. References carry their graph source, member index and actual topology ID; they are not display indices or bakeable geometry.",
            vec![geometry()],
            vec![output("edges", EdgeRefs, edge()), output("faces", FaceRefs, face()), output("vertices", VertexRefs, vertex())]),
        spec("brep.select_edges", "Select Native Edges", Solid, true,
            "Select zero-based indices within each source member's input list; an empty index list keeps all. A nonzero world direction selects parallel straight edges in either orientation; zero direction disables that filter. Preview the chosen original rails.",
            vec![input("edges", EdgeRefs, edge()), input("indices", FloatList, empty_float_list()), input("direction", Vec3, v(0.,0.,0.))],
            vec![output("edges", EdgeRefs, edge())]),
        spec("brep.select_faces", "Select Native Faces", Solid, true,
            "Select zero-based indices within each source member's input list; an empty index list keeps all. A nonzero world direction selects planar faces with matching outward normal; zero direction disables that filter.",
            vec![input("faces", FaceRefs, face()), input("indices", FloatList, empty_float_list()), input("direction", Vec3, v(0.,0.,0.))],
            vec![output("faces", FaceRefs, face())]),
        spec("solid.fillet_edges_exact", "Fillet Native Edges", Solid, true,
            "Round the selected original native rails on the same input body or body group, with the radius in metres. Genuine analytic blends; an empty selection keeps the input. Bake is separate.",
            vec![geometry(), input("edges", EdgeRefs, edge()), input("radius", Float, f(0.1))],result()),
        spec("solid.chamfer_edges_exact", "Chamfer Native Edges", Solid, true,
            "Bevel the selected original native rails on the same input body or body group, with equal setback in metres on each support. An empty selection keeps the input. Bake is separate.",
            vec![geometry(), input("edges", EdgeRefs, edge()), input("distance", Float, f(0.1))],result()),
        spec("solid.shell_openings_exact", "Shell With Openings", Solid, true,
            "Hollow every input body at positive inward thickness in metres, with its selected original native faces removed as openings. A member with no selected face receives a sealed cavity. No automatic thickness clamp.",
            vec![geometry(), input("faces", FaceRefs, face()), input("thickness", Float, f(0.1))],result()),
        spec("brep.extract_faces", "Extract Native Faces", Solid, true,
            "Copy selected native faces in place into independent open B-Rep sheets with their genuine trims; the original bodies are unchanged. Bake the explicit geometry output to publish the sheets.",
            vec![input("faces", FaceRefs, face())],result()),
    ]
}
