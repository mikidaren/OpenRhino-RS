import { stageBlockPlacement } from "./blockPlacement";
import type { BlockEditContext } from "./blockTransaction";
import type { GumballTransformDelta } from "../types/blueprint";

type Finish = (delta:GumballTransformDelta)=>boolean|undefined;

// Linked selections only. false restores the viewport preview before any
// writes. undefined delegates a validated translation to the legacy copier.
export function guardBlockCopy(
  ids:string[], start:BlockEditContext, read:()=> (BlockEditContext & {ids:string[]}) | null,
  move:Finish|undefined, reject:()=>void,
):Finish {
  return delta=>{
    if(!delta.copy) return move?.(delta);
    const id=ids[0], live=read();
    if(id && ids.length===1 && live && live.ids.length===1 && live.ids[0]===id &&
       live.session===start.session && live.revision===start.revision &&
       live.scene.blockInstances===start.scene.blockInstances && live.scene.blocks===start.scene.blocks &&
       live.scene.sceneMeshes===start.scene.sceneMeshes && !start.unavailable.has(id) &&
       delta.scale.every(s=>s===1) && delta.rotateDeg.every(a=>a===0) && !delta.scaleMatrix) {
      const {blocks,blockInstances,sceneMeshes:meshes}=live.scene;
      const owner=blockInstances.find(i=>i.objectIds.length===1 && i.objectIds[0]===id);
      if(owner && stageBlockPlacement({blocks,blockInstances,meshes},owner.id,
        {...delta,copy:false},live.unavailable).ok) return;
    }
    reject();
    return false;
  };
}
