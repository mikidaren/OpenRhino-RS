import type { NodeSpec, PinDef, PinValue } from "../../types/blueprint";

// Browser editor metadata for the Rust physics nodes. The browser does not
// solve constraints; it forwards the graph to the shared native/WASM host.
export function buildPhysicsCatalog(): NodeSpec[] {
  const float = (value: number): PinValue => ({ kind: "Float", value });
  const list = (): PinValue => ({ kind: "FloatList", value: [] });
  const points = (): PinValue => ({ kind: "Vec3List", value: [] });
  const goals = (): PinValue => ({ kind: "PhysicsGoals", value: [] });
  const pin = (id: string, value: PinValue, direction: PinDef["direction"] = "Input"): PinDef => ({
    id, name: id.split("_").map(word => word[0].toUpperCase() + word.slice(1)).join(" "),
    pin_type: value.kind, direction, default_value: value,
  });
  const output = (id: string, value: PinValue) => pin(id, value, "Output");
  const node = (id: string, title: string, description: string, inputs: PinDef[], outputs = [output("goals", goals())]): NodeSpec => ({
    kind: `physics.${id}`, title, category: "Math", is_pure: true, description, inputs, outputs,
  });
  return [
    node("anchor", "Anchor Points", "Pin zero-based particle indices in place. Leave Targets empty to use their original locations; otherwise supply one target per index.",
      [pin("indices", list()), pin("targets", points())]),
    node("spring", "Length Springs", "Connect paired A and B particle indices by elastic lengths. Leave Rest Lengths empty to use starting distances, supply one common distance or one per pair. Lengths use model units.",
      [pin("a", list()), pin("b", list()), pin("rest_lengths", list()), pin("stiffness", float(1))]),
    node("clamp_length","Clamp Length","Apply an elastic correction only outside the length interval. Leave Min Lengths empty for tension-only with an upper bound, or Max Lengths empty for compression-only with a lower bound. One number broadcasts; otherwise provide one per paired index. Bounds are model units.",
      [pin("a", list()), pin("b", list()), pin("min_lengths", list()), pin("max_lengths", list()), pin("stiffness", float(1))]),
    node("equalize_lengths","Equalize Lengths","Relax paired member lengths toward their current group mean. The mean can change under other goals. Connect several groups through Merge Physics Goals to equalize independent groups.",
      [pin("a", list()), pin("b", list()), pin("stiffness", float(1))]),
    node("load", "Point Loads", "Apply the same constant force vector to each zero-based particle index. Negative Z pulls downward. Force and stiffness are relative form-finding parameters.",
      [pin("indices", list()), pin("force", { kind: "Vec3", value: { x: 0, y: 0, z: -1 } })]),
    node("angle", "Angle Goals", "Keep the angle A–Pivot–B. Supply equal-sized index lists; Rest Angles are radians, empty for starting angles or one value to share across all triplets.",
      [pin("a", list()), pin("pivot", list()), pin("b", list()), pin("rest_angles", list()), pin("stiffness", float(1))]),
    node("planarize", "Planarize Panels", "Flatten each index group toward its own best-fit plane. Use Indices for one panel or supply one panel per Groups tree branch.",
      [pin("indices", list()), pin("groups", { kind: "FloatTree", value: [] }), pin("stiffness", float(1))]),
    node("on_plane", "On Plane", "Guide the selected particles onto an authored plane in world coordinates. Motion along the plane is free.",
      [pin("indices", list()), pin("plane", { kind: "Plane", value: { origin: { x: 0, y: 0, z: 0 }, x_axis: { x: 1, y: 0, z: 0 },
          y_axis: { x: 0, y: 1, z: 0 }, normal: { x: 0, y: 0, z: 1 } } }),
        pin("stiffness", float(1))]),
    node("direction_angle", "Direction Angle", "Set the angle between separate oriented segments A→B and C→D. Use 0 radians for parallel in the same direction and π/2 for perpendicular. Empty Rest Angles preserves the initial angle.",
      [pin("a", list()), pin("b", list()), pin("c", list()), pin("d", list()),
        pin("rest_angles", list()), pin("stiffness", float(1))]),
    node("hinge", "Hinge Fold", "Set the signed fold angle around the shared edge A→B. C and D are the opposite vertices of panels ABC and BAD. Use radians in [−π, π]; leave Rest Angles empty to keep each original fold.",
      [pin("a", list()), pin("b", list()), pin("c", list()), pin("d", list()),
        pin("rest_angles", list()), pin("stiffness", float(1))]),
    node("sphere_collision", "Sphere Collision", "Repel overlapping particle spheres. Enter one common radius or one per index, in model units. Soft contact can retain some penetration under other loads; inspect Max Penetration on the solver.",
      [pin("indices", list()), pin("radii", { kind: "FloatList", value: [0.5] }), pin("stiffness", float(1))]),
    node("area_tension", "Area Tension", "Pull triangular or quadrilateral mesh faces toward smaller area. Face branches contain three or four zero-based particle indices; quads split along the first-to-third diagonal. Fix boundaries and combine with loads or springs for a membrane study.",
      [pin("faces", { kind: "FloatTree", value: [] }), pin("tension", float(1))]),
    node("pressure", "Mesh Pressure", "Apply signed pressure to a closed, consistently wound triangle or quad mesh. Quads split along the first-to-third diagonal, including nonplanar quads. Positive pressure expands, negative contracts. Combine with anchors and springs or area tension; this is form finding, not structural certification.",
      [pin("faces", { kind: "FloatTree", value: [] }), pin("pressure", float(1))]),
    node("merge_goals", "Merge Physics Goals", "Combine goal lists A–D in order. Leave unused sockets empty or chain merges for additional lists.",
      ["a", "b", "c", "d"].map(id => pin(id, goals()))),
    node("solve", "Form-Finding Solver", "Relax the point network with the combined goals. Connect Points to a curve, mesh or native member node for preview. Outputs include a relative force residual, distance and penetration errors in model units and angle error in radians. Iteration limit returns a finite intermediate result, not a structural certificate.",
      [pin("points", points()), pin("goals", goals()), pin("max_iterations", { kind: "Int", value: 300 }),
        pin("force_tolerance", float(1e-6))],
      [output("points", points()), output("status", { kind: "String", value: "equilibrium" }),
        output("iterations", { kind: "Int", value: 0 }), output("max_free_force", float(0)),
        output("max_distance_error", float(0)), output("max_angle_error", float(0)),
        output("max_penetration", float(0))]),
  ];
}
