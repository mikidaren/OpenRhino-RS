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
    // Scene/bake order may differ from definition order. Each staged
    // member is guaranteed a fresh output at its source index by bakeTransformed.
    const members = instance.objectIds.map(member => ids.get(member)!);
    const id = newOwnerId();
    added.push({...instance,id,objectIds:members,
      ...(instance.instanceId !== undefined ? {instanceId:id} : {}),
      ...(instance.memberIds ? {memberIds:[...members]} : {})});
  }
  return { blockInstances: [...original,...added] };
}
