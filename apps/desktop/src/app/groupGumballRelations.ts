import { affinePointTransform } from "../core/geometry/meshPlacement";
import { bindBlockInstanceSlots } from "./blockInstanceAliases";
import { cloneCopiedGroups } from "./groupCopy";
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
  const mapPoint = affinePointTransform({
    translate: delta.translate,
    rotateDeg: delta.rotateDeg,
    scale: delta.scale,
    scaleMatrix: delta.scaleMatrix,
    pivot: delta.pivot,
  });
  const placed = (source: BlockInstance): BlockInstance => ({
    ...source,
    insertion: mapPoint(source.insertion),
    scale: source.scale * scale,
    angleDeg: source.angleDeg + delta.rotateDeg[2],
  });
  const instances = blockInstancesRef.current;
  const edit = groupEditCtxRef.current;
  if (!delta.copy) {
    if (edit?.kind === "block") return {};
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
  if (edit?.kind === "block") return patch;
  const nextGroups = cloneCopiedGroups(
    groupsRef.current,
    copies,
    edit?.kind === "group" ? edit.name : undefined,
  );
  if (nextGroups) patch.groups = nextGroups;
  return patch;
}
