import type {BlueprintGraph} from "../../types/blueprint";
import type {BlueprintTopologyKind} from "../../types/blueprintPreviewVisual";
/** Exact Rust visual-only ports; mirror brep_v2_visual_preview.rs. Do not
 * infer Point from arbitrary Vec3 (e.g. rotation axis/normal/direction). */
const curves = new Set(["curve.line","curve.circle","curve.circle_plane","curve.arc","curve.arc_plane",
  "curve.rectangle","curve.rectangle_plane","curve.polygon","curve.polyline","nurbs.curve_high_degree",
  "curve.join_native","curve.offset_native","nurbs.rebuild_curve","curve.sub_curve","curve.fillet_corners","curve.catenary","curve.parabola","curve.hyperbola","list.polyline_from_points","list.nurbs_from_points","nurbs.blend_curves"]);
const curveCollections = new Set(["list.collect_curves","list.collect_curves_dynamic"]);
export const isNativeCurveCollectionKind=(kind:string|undefined|null)=>!!kind&&curveCollections.has(kind);
const points = new Set(["list.make_vec3","list.move_points","list.cull_bool_points","list.curve_divide","nurbs.perp_frames",
  "tree.make_vec3","tree.cull_points","tree.partition_points","tree.flatten_points","tree.graft_points",
  "tree.simplify_points","tree.shift_points","tree.replace_point_path_prefix",
  "physics.solve","physics.mesh_topology","physics.grid_mesh"]);
export function supportedBlueprintVisualPorts(kind:string):readonly string[]{
  if(kind==="brep.deconstruct_topology")return ["edges","faces","vertices"];
  if(kind==="brep.select_edges")return ["edges"];
  if(kind==="brep.select_faces")return ["faces"];
  if(curves.has(kind))return ["curve"];
  if(curveCollections.has(kind))return ["curves"];
  if(points.has(kind))return ["points"];
  switch(kind){
    case "input.vec3": case "math.make_vec3":return ["vec"];
    case "plane.construct":return ["plane"];
    case "plane.closest_point":return ["point"];
    case "list.cross_reference_points":return ["a","b"];
    case "math.brep_mass_props":return ["quantity_report"];
    case "plane.deconstruct":return ["origin"];
    case "physics.mesh_display":
    case "vector.display":return ["display"]; // internal receipt, not a data pin
    default:return [];
  }
}

/** A face reference cannot stand in for an edge or an authoring Body. */
export function blueprintTopologyPortKind(kind:string,port:string):BlueprintTopologyKind|undefined{
  if(kind==="brep.deconstruct_topology"||kind==="brep.select_edges"||kind==="brep.select_faces"){
    if(!supportedBlueprintVisualPorts(kind).includes(port))return;
    return port==="edges"?"edge":port==="faces"?"face":port==="vertices"?"vertex":undefined;
  }
}

const curveTransforms=new Set(["transform.move","transform.rotate_z","transform.rotate_axis","transform.scale",
  "transform.scale_xyz","transform.mirror"]);
export const isNativeCurveTransformKind=(kind:string|undefined|null)=>!!kind&&curveTransforms.has(kind);
/** A Geometry transform socket preserves the actual authored source type.
 * The graph's wires, never a returned Mesh or curve-looking label, decide
 * whether the requested output can only be a native visual curve. */
export function nativeBlueprintCurveLineage(graph:BlueprintGraph){
  const nodes=new Map(graph.nodes.map(n=>[n.id,n.kind]));
  const incoming=new Map<string,BlueprintGraph["wires"][number]|null>();
  for(const w of graph.wires)if(w.to_pin==="geometry")incoming.set(w.to_node,incoming.has(w.to_node)?null:w);
  return (node:string,port:string):boolean=>{
    const seen=new Set<string>();
    for(;;){
      const kind=nodes.get(node);
      if(!kind)return false;
      if(port==="curve"&&curves.has(kind)||port==="curves"&&curveCollections.has(kind))return true;
      if(port!=="geometry"||!curveTransforms.has(kind)||seen.has(node))return false;
      seen.add(node);
      const w=incoming.get(node);if(!w)return false;
      node=w.from_node;port=w.from_pin;
    }
  };
}
