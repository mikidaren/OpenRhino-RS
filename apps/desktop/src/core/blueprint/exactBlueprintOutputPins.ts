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
export function sameExactBlueprintOutput(kind:string|undefined,a:string,b:string):boolean {
  if(a===b)return true;
  if(kind==="panel.diagrid_brep")
    return [["frames","frames_brep"],["glass","glass_brep"]].some(pair=>pair.includes(a)&&pair.includes(b));
  return ["nurbs.loft","nurbs.extrude","nurbs.revolve","nurbs.cylinder","nurbs.torus","nurbs.planar_trimmed","nurbs.sweep1","nurbs.sweep2","nurbs.sphere"].includes(kind??"")&&
    (a==="geometry"||a==="brep")&&(b==="geometry"||b==="brep");
}
