/** Exact Rust visual-only ports; mirror brep_v2_visual_preview.rs. Do not
 * infer Point from arbitrary Vec3 (e.g. rotation axis/normal/direction). */
const curves = new Set(["curve.line","curve.circle","curve.circle_plane","curve.arc","curve.arc_plane",
  "curve.rectangle","curve.rectangle_plane","curve.polygon","curve.polyline","nurbs.curve_high_degree"]);
const points = new Set(["list.make_vec3","list.move_points","list.cull_bool_points","list.curve_divide",
  "tree.make_vec3","tree.cull_points","physics.solve"]);
export function supportedBlueprintVisualPorts(kind:string):readonly string[]{
  if(curves.has(kind))return ["curve"];
  if(points.has(kind))return ["points"];
  switch(kind){
    case "input.vec3": case "math.make_vec3":return ["vec"];
    case "plane.closest_point":return ["point"];
    case "plane.deconstruct":return ["origin"];
    case "vector.display":return ["display"]; // internal receipt, not a data pin
    default:return [];
  }
}
