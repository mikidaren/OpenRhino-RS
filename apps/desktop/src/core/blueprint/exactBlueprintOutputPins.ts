/** Only catalog inputs that carry B-Rep geometry are exact output sinks.
 * Execution, names and material/path controls must not mint a body route. */
export function exactBlueprintOutputInputPin(kind:string|undefined):"geometry"|"brep"|undefined {
  switch(kind) {
    case "output.viewport": return "geometry";
    case "output.nurbs_brep": return "brep";
    default: return undefined;
  }
}


/** Exact aliases describe one native authored output, not a second body. */
export const MAX_EXACT_BLUEPRINT_BODIES = 32768;
const GEOMETRY_PAIR:readonly string[]=Object.freeze(["geometry","brep"]);
const DIAGRID_PAIRS:readonly (readonly string[])[]=Object.freeze([
  Object.freeze(["frames","frames_brep"]),Object.freeze(["glass","glass_brep"]),
]);

/** Canonical ordered static pair. Array2D is deliberately absent:
 * geometry and list share an owner only when the evaluated receipt says so. */
export function exactBlueprintStaticAliasPair(kind:string|undefined,port:string):readonly string[]|undefined {
  if(kind==="panel.diagrid_brep")return DIAGRID_PAIRS.find(pair=>pair.includes(port));
  if(["nurbs.loft","nurbs.extrude","nurbs.revolve","nurbs.cylinder","nurbs.torus","nurbs.planar_trimmed","nurbs.trim_srf","nurbs.offset_shell","nurbs.sweep1","nurbs.sweep2","nurbs.sphere"].includes(kind??"")&&
    GEOMETRY_PAIR.includes(port))return GEOMETRY_PAIR;
}
export function sameExactBlueprintOutput(kind:string|undefined,a:string,b:string):boolean {
  return a===b||!!exactBlueprintStaticAliasPair(kind,a)?.includes(b);
}
