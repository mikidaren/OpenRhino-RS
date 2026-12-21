type PickInput = {
  id: string;
  mode: "replace" | "add" | "toggle" | "remove";
  groups: readonly {name:string; ids:readonly string[]}[];
  instances: readonly {objectIds:readonly string[]}[];
  edit: unknown;
  meshes: readonly {id:string; layer?:string}[];
  curves: readonly {id?:string; layer?:string}[];
  layers: readonly {name:string; layerLocked?:unknown; layerHidden?:unknown}[];
  blocked: readonly string[];
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
};

type Selection = {blocked:true} | {blocked:false; selectedMeshIds:string[]; selectedCurveIds:string[]};

/** A single viewport click emits only its winning kind. Resolve a mixed group
 * once, before publishing either selection. A standalone replacement may also
 * clear the other kind of a mixed selection. Null delegates;
 * blocked leaves both previous selections untouched. */
export function mixedGroupPick(input: PickInput): Selection | null {
  if (input.edit) return null;
  const owners = input.groups.filter(group => group.ids.includes(input.id));
  const blocks = input.instances.filter(instance => instance.objectIds.includes(input.id));
  if (!owners.length && !blocks.length) return replaceStandalone(input);

  const members = new Set([...owners.flatMap(group => group.ids),...blocks.flatMap(block => block.objectIds)]);
  const meshes: string[] = [], curves: string[] = [];
  const seen = new Set<string>();
  const masked = new Set(input.layers.filter(l => l.layerHidden || l.layerLocked).map(l => l.name.toLowerCase()));
  const blocked = new Set(input.blocked);
  for (const [objects, ids] of [[input.meshes, meshes], [input.curves, curves]] as const) {
    for (const {id, layer} of objects) {
      if (!id || !members.has(id)) continue;
      if (seen.has(id)) return {blocked:true};
      seen.add(id);
      if (masked.has((layer || "Default").toLowerCase())) blocked.add(id);
      ids.push(id);
    }
  }
  if (seen.size !== members.size) return {blocked:true};
  if (!meshes.length || !curves.length) return null;

  // No partial mixed picks or implied edits to another group or linked block.
  if (owners.length+blocks.length !== 1 || meshes.some(id => blocked.has(id)) || curves.some(id => blocked.has(id)) ||
      input.instances.some(b => b !== blocks[0] && b.objectIds.some(id => members.has(id))) ||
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
  const layer = (mesh[0]?.layer || curve[0]?.layer || "Default").toLowerCase();
  if (input.layers.some(l => l.name.toLowerCase() === layer && (l.layerHidden || l.layerLocked))) return null;
  return { blocked:false, selectedMeshIds:mesh.length ? [id] : [], selectedCurveIds:curve.length ? [id] : [] };
}
