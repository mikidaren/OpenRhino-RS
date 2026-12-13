import type { OpenRhinoBlockInstance } from "../core/projectIO";
import type { stageBlockMoves } from "./blockMove";

type Placement = Extract<ReturnType<typeof stageBlockMoves>, {ok:true}>;

/** Keep original owners intact. Pair the validated translated placements
 * with bakeTransformed's actual output IDs, in editable source order. */
export function copiedBlockPatch(
  original: OpenRhinoBlockInstance[], placement: Placement | undefined,
  sources: readonly {id:string}[], bakedIds: readonly string[], newOwnerId: () => string,
) {
  const staged = placement?.patch.blockInstances;
  if (!staged) return {};
  const ids = new Map(sources.map((s,i)=>[s.id,bakedIds[i]]));
  const added: OpenRhinoBlockInstance[] = [];
  for (const instance of staged) {
    const source = instance.objectIds[0];
    if (!source || !placement.moved.has(source)) continue;
    const mesh = ids.get(source);
    if (!mesh) continue;
    const id = newOwnerId();
    added.push({...instance,id,objectIds:[mesh],
      ...(instance.instanceId !== undefined ? {instanceId:id} : {}),
      ...(instance.memberIds ? {memberIds:[mesh]} : {})});
  }
  return { blockInstances: [...original,...added] };
}
