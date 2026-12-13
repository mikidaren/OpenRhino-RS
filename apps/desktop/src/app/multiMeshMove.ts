import { stageBlockPlacement } from "./blockPlacement";
import type { TriMeshData } from "../types/blueprint";

type Scene = Parameters<typeof stageBlockPlacement>[0];
type Owner = Scene["blockInstances"][number];

/** Insert merges the definition into one mesh. Edit Block appends each
 * additional mesh separately in definition order. Validate the merged
 * prefix and each appended slot using the same D1 world-space checks. */
export function stageMultiMeshMove(scene: Scene, owner: Owner, selected: ReadonlySet<string>,
  translate: [number,number,number], unavailable: ReadonlySet<string>) {
  const ids = owner.objectIds;
  const def = scene.blocks.find(b=>b.name===owner.blockName);
  if (!def || def.curves.length || def.meshes.length < ids.length ||
      new Set(ids).size !== ids.length || !ids.every(id=>selected.has(id)) ||
      (owner.memberIds && (owner.memberIds.length !== ids.length ||
        owner.memberIds.some((id,i)=>id!==ids[i])))) {
    return { ok:false as const, error:"Select all members of one complete mesh block. Mixed curve blocks are not supported." };
  }
  const prefix = def.meshes.length - ids.length + 1;
  const changed: TriMeshData[] = [];
  let insertion = owner.insertion;
  for (const [i,id] of ids.entries()) {
    const meshes = i===0 ? def.meshes.slice(0,prefix) : def.meshes.slice(prefix+i-1,prefix+i);
    const slot = {...owner,objectIds:[id],memberIds:[id]};
    const originals = scene.meshes.filter(m=>m.id===id);
    const staged = stageBlockPlacement({
      blocks:scene.blocks.map(b=>b===def ? {...def,meshes} : b),
      blockInstances:scene.blockInstances.map(b=>b===owner ? slot : b),
      meshes:originals,
    },owner.id,{mode:"translate",translate,pivot:[0,0,0],scale:[1,1,1],rotateDeg:[0,0,0]},unavailable);
    if (!staged.ok) return staged;
    // Translation cannot alter the authored shading normals.
    changed.push({...staged.next.meshes[0]!,normals:originals[0]!.normals});
    insertion = staged.next.blockInstances.find(b=>b.id===owner.id)!.insertion;
  }
  return {ok:true as const,changed,next:{...scene,
    blockInstances:scene.blockInstances.map(b=>b===owner ? {...owner,insertion} : b)}};
}
