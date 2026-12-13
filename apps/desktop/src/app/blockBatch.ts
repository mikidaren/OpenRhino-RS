import { restoreBlockLinks, type BlockEditContext } from "./blockTransaction";
import { stageSeparatePlacement } from "./stageSeparatePlacement";
import { stageBlockPlacement } from "./blockPlacement";
import type { GumballTransformDelta } from "../types/blueprint";

type Patch = Pick<BlockEditContext["scene"],"sceneMeshes"|"blockInstances">;

/** One drag, one source snapshot, one commit. Never feed one instance's
 * intermediate geometry into the next or fall through on partial failure. */
export function beginBlockBatch(
  ids:string[], start:BlockEditContext,
  read:()=> (BlockEditContext & {ids:string[]}) | null,
  publish:(patch:Patch)=>void, report:(message:string)=>void,
) {
  const reject=(message:string)=>{ report(message); return false; };
  const {scene}=start;
  let finished=false;
  return (delta:GumballTransformDelta)=>{
    if(delta.copy) return;
    if(finished) return false;
    finished=true;
    const live=read();
    if(!live || live.session!==start.session || live.revision!==start.revision ||
       live.scene.sceneMeshes!==scene.sceneMeshes || live.scene.sceneCurves!==scene.sceneCurves ||
       live.scene.blockInstances!==scene.blockInstances || live.scene.blocks!==scene.blocks)
      return reject("Document changed. Restart the drag.");
    const selected=new Set(ids);
    if(ids.length<2 || selected.size!==ids.length || live.ids.length!==ids.length ||
       live.ids.some(id=>!selected.has(id)) || new Set(live.ids).size!==ids.length)
      return reject("Selection changed or incomplete. Select unlocked whole mesh blocks.");
    const links=restoreBlockLinks(scene);
    if(!links.ok) return reject(links.error);
    const source={blocks:scene.blocks,blockInstances:scene.blockInstances,meshes:scene.sceneMeshes};
    const unavailable=new Set([...start.unavailable,...live.unavailable]);
    const owners=new Set(ids.map(id=>links.index.get(id)));
    if(owners.size===1 && !owners.has(undefined)) {
      const staged=stageSeparatePlacement(source,ids,delta,unavailable);
      if(!staged.ok) return reject(staged.error);
      publish({sceneMeshes:staged.next.meshes,blockInstances:staged.next.blockInstances});
      return true;
    }
    const patch={sceneMeshes:scene.sceneMeshes.slice(),blockInstances:scene.blockInstances.slice()};
    for(const id of ids) {
      const owner=links.index.get(id);
      if(!owner) return reject("Select only whole single-mesh blocks, without unrelated geometry.");
      const staged=stageBlockPlacement(source,owner,delta,unavailable);
      if(!staged.ok) return reject(staged.error);
      const i=source.meshes.findIndex(m=>m.id===id);
      const j=source.blockInstances.findIndex(b=>b.id===owner);
      patch.sceneMeshes[i]=staged.next.meshes[i]!;
      patch.blockInstances[j]=staged.next.blockInstances[j]!;
    }
    publish(patch);
    return true;
  };
}
