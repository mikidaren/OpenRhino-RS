type Members = {meshIds?:readonly string[]; curveIds?:readonly string[]};
type LayerMask = {name:string; layerLocked?:Members; layerHidden?:Members};
type PickInput = {
  id: string;
  mode: "replace" | "add" | "toggle" | "remove";
  groups: readonly {name:string; ids:readonly string[]}[];
  instances: readonly {objectIds:readonly string[]}[];
  edit: unknown;
  meshes: readonly {id:string; layer?:string}[];
  curves: readonly {id?:string; layer?:string}[];
  layers: readonly LayerMask[];
  blocked: readonly string[];
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
};

type Selection = {blocked:true} | {blocked:false; selectedMeshIds:string[]; selectedCurveIds:string[]};

/** Layer badges describe owned object marks, not a blanket layer ban.
 * Real per-object hidden/locked IDs are also passed in blocked. A legacy
 * malformed mask with no ownership arrays remains conservative. */
function maskedMember(layers:readonly LayerMask[],layer:string|undefined,id:string,kind:keyof Members) {
  const key=(layer||"Default").toLowerCase();
  return layers.some(entry=>entry.name.toLowerCase()===key&&[entry.layerHidden,entry.layerLocked].some(mask=>
    mask&&((!mask.meshIds&&!mask.curveIds)||mask[kind]?.includes(id))));
}

/** A single viewport click emits only its winning kind. Resolve a mixed group
 * once, before publishing either selection. A standalone replacement may also
 * clear the other kind of a mixed selection. Null delegates;
 * blocked leaves both previous selections untouched. */
export function mixedGroupPick(input: PickInput): Selection | null {
  if (input.edit) return null;
  const owners = input.groups.filter(group => group.ids.includes(input.id));
  if (!owners.length) return replaceStandalone(input);

  const members = new Set(owners.flatMap(group => group.ids));
  const meshes: string[] = [], curves: string[] = [];
  const seen = new Set<string>();
  const blocked = new Set(input.blocked);
  for (const [objects, ids, kind] of [[input.meshes, meshes, "meshIds"], [input.curves, curves, "curveIds"]] as const) {
    for (const {id, layer} of objects) {
      if (!id || !members.has(id)) continue;
      if (seen.has(id)) return {blocked:true};
      seen.add(id);
      if (maskedMember(input.layers,layer,id,kind)) blocked.add(id);
      ids.push(id);
    }
  }
  if (seen.size !== members.size) return {blocked:true};
  if (!meshes.length || !curves.length) return null;

  // No partial mixed picks or implied edits to another group or linked block.
  if (owners.length !== 1 || meshes.some(id => blocked.has(id)) || curves.some(id => blocked.has(id)) ||
      input.instances.some(b => b.objectIds.some(id => members.has(id))) ||
      input.groups.some(g => g !== owners[0] && g.ids.some(id => members.has(id)))) return {blocked:true};

  const nextMeshes = new Set(input.mode === "replace" ? [] : input.selectedMeshIds);
  const nextCurves = new Set(input.mode === "replace" ? [] : input.selectedCurveIds);
  const remove = input.mode === "remove" || (input.mode === "toggle" &&
    meshes.every(id => nextMeshes.has(id)) && curves.every(id => nextCurves.has(id)));
  for (const id of meshes) remove ? nextMeshes.delete(id) : nextMeshes.add(id);
  for (const id of curves) remove ? nextCurves.delete(id) : nextCurves.add(id);
  return {blocked:false,selectedMeshIds:[...nextMeshes],selectedCurveIds:[...nextCurves]};
}

/** Preserve both-kind replacement semantics after an SKP import/SelLast
 * as well as after a group click. Never reroute modified or grouped picks. */
function replaceStandalone(input: PickInput): Selection | null {
  const { id, mode, groups, instances, selectedMeshIds, selectedCurveIds } = input;
  if (mode !== "replace" || !groups.length || !selectedMeshIds.length || !selectedCurveIds.length ||
      input.blocked.includes(id) || instances.some(b => b.objectIds.includes(id))) return null;

  const mesh = input.meshes.filter(item => item.id === id);
  const curve = input.curves.filter(item => item.id === id);
  if (mesh.length + curve.length !== 1) return null;
  if (maskedMember(input.layers,mesh[0]?.layer||curve[0]?.layer,id,mesh.length?"meshIds":"curveIds")) return null;
  return { blocked:false, selectedMeshIds:mesh.length ? [id] : [], selectedCurveIds:curve.length ? [id] : [] };
}
