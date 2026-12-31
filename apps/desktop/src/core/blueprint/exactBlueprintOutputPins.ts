/** Only catalog inputs that carry B-Rep geometry are exact output sinks.
 * Execution, names and material/path controls must not mint a body route. */
export function exactBlueprintOutputInputPin(kind:string|undefined):"geometry"|"brep"|undefined {
  switch(kind) {
    case "output.viewport": return "geometry";
    case "output.nurbs_brep": return "brep";
    default: return undefined;
  }
}


/** Both exact Loft/Extrude output names reference the same evaluated B-Rep. */
export function sameExactBlueprintOutput(kind:string|undefined,a:string,b:string):boolean {
  return a===b||((kind==="nurbs.loft"||kind==="nurbs.extrude")&&
    (a==="geometry"||a==="brep")&&(b==="geometry"||b==="brep"));
}
