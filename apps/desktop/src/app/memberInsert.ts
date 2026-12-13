import type { OpenRhinoBlockDef, OpenRhinoBlockInstance } from "../core/projectIO";
import type { TriMeshData } from "../types/blueprint";
import { stageBlockMoves } from "./blockMove";

const fail = (error:string) => ({ok:false as const,error});

// The world meshes already went through blockGeometry. Keep each slot's
// material instead of combining them, and never split existing owners.
export function stageSeparateInsert(
  def: OpenRhinoBlockDef,
  world: TriMeshData[],
  owner: OpenRhinoBlockInstance,
  occupied: ReadonlySet<string>,
  layer: string,
) {
  if (def.curves.length || def.meshes.length < 2 || def.meshes.some(m => m.bakeSource))
    return fail("Members=Separate requires a standalone multi-mesh definition without curves.");
  const ids = owner.objectIds;
  const all = [owner.id, ...ids];
  if (owner.blockName !== def.name || ids.length !== def.meshes.length || world.length !== ids.length ||
      new Set(all).size !== all.length || all.some(id => !id || occupied.has(id)) ||
      world.some((m,i) => m.id !== def.meshes[i]!.id))
    return fail("Invalid or conflicting member slots.");
  const meshes = world.map((m,i) => ({...m, id:ids[i]!, layer, name:def.name+" <Block> "+(i+1)}));
  // Accept only owners that the existing multi-member placement path can reproduce.
  const check = stageBlockMoves({blocks:[def],blockInstances:[owner],meshes}, ids, [0,0,0], new Set());
  if (!check.ok) return fail(check.error);
  return {ok:true as const,meshes,owner};
}
