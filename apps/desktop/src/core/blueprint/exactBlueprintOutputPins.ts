/** Only catalog inputs that carry B-Rep geometry are exact output sinks.
 * Execution, names and material/path controls must not mint a body route. */
export function exactBlueprintOutputInputPin(kind:string|undefined):"geometry"|"brep"|undefined {
  switch(kind) {
    case "output.viewport": return "geometry";
    case "output.nurbs_brep": return "brep";
    default: return undefined;
  }
}
