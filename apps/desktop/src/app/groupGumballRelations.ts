import { bindBlockInstanceSlots } from "./blockInstanceAliases";
import type { BlockInstance } from "./appHelpers";
import type { DocSnapshot } from "./types";
import type { GumballTransformDelta } from "../types/blueprint";
import type { GroupBlockController } from "./useGroupBlockController";

/** Stage links alongside transformed scene buffers; never mutate live ownership
 * before the document store has admitted the combined geometry/history edit. */
export function stageGroupGumballRelations(
  {groupsRef, blockInstancesRef, blockObjectMapRef, groupEditCtxRef}: GroupBlockController,
  delta: GumballTransformDelta,
  movedIds: readonly string[], sources: readonly {id: string}[], meshIds: readonly string[],
  curves: readonly {id?: string}[], curveIds: readonly string[], newBlockId: () => string,
): Pick<DocSnapshot, "blockInstances" | "groups"> {
  const avg = (delta.scale[0] + delta.scale[1] + delta.scale[2]) / 3;
  const scale = Math.abs(avg) > 1e-9 ? avg : 1;
  const placed = (source: BlockInstance): BlockInstance => ({
    ...source, insertion: [source.insertion[0] + delta.translate[0],
      source.insertion[1] + delta.translate[1], source.insertion[2] + delta.translate[2]],
    scale: source.scale * scale, angleDeg: source.angleDeg + delta.rotateDeg[2],
  });
  const instances = blockInstancesRef.current;
  if (!delta.copy) {
    if (groupEditCtxRef.current) return {};
    const owners = new Set(movedIds.map(id => blockObjectMapRef.current.get(id)).filter(Boolean));
    return owners.size ? {blockInstances: instances.map(inst => owners.has(inst.id) ? placed(inst) : inst)} : {};
  }

  const copies = new Map<string, string>();
  sources.forEach((mesh, i) => { if (meshIds[i]) copies.set(mesh.id, meshIds[i]); });
  curves.forEach((curve, i) => { if (curve.id && curveIds[i]) copies.set(curve.id, curveIds[i]); });
  const patch: Pick<DocSnapshot, "blockInstances" | "groups"> = {};
  const linked = instances.flatMap(inst => {
    const ids = inst.objectIds.map(id => copies.get(id)).filter((id): id is string => !!id);
    return ids.length && ids.length === inst.objectIds.length
      ? [bindBlockInstanceSlots(placed(inst),newBlockId(),ids)] : [];
  });
  if (linked.length) patch.blockInstances = [...instances, ...linked];
  if (groupEditCtxRef.current) return patch;
  const groups = [...groupsRef.current];
  for (const g of groupsRef.current) {
    if (!g.ids.length || !g.ids.every(id => copies.has(id))) continue;
    let n = groups.length + 1;
    const name = () => `Group ${String(n).padStart(2, "0")}`;
    while (groups.some(existing => existing.name === name())) n++;
    groups.push({name: name(), ids: g.ids.map(id => copies.get(id)!)});
  }
  if (groups.length !== groupsRef.current.length) patch.groups = groups;
  return patch;
}
