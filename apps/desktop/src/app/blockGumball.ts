import { prepareBlockEdit,type BlockEditContext } from "./blockTransaction";
import type { GumballTransformDelta } from "../types/blueprint";

/** Only a complete mesh-only instance. No changes to mixed, group edit,
 * free geometry or copy behavior. Capture document identity at pointerdown;
 * compute the final transform at mouseup, never from a preview mesh. */
export function beginBlockGumball(
  objectId:string, start:BlockEditContext,
  current:()=>BlockEditContext|null,
  publish:(patch:Pick<BlockEditContext["scene"],"sceneMeshes"|"blockInstances">)=>void,
  report:(error:string)=>void,
){
  const instance=start.scene.blockInstances.find(b=>b.objectIds.includes(objectId));
  if(!instance || instance.objectIds.length!==1) return;
  let finished=false;
  return (delta:GumballTransformDelta)=>{
    if (delta.copy) return;
    if(finished) return false;
    finished=true;
    const live=current();
    if(!live) { report("Block selection changed during the drag.");return false; }
    const draft=prepareBlockEdit(start,instance.id,delta);
    if(!draft.ok){report(draft.error);return false;}
    const result=draft.confirm(live);
    if(!result.ok){report(result.error);return false;}
    publish(result.patch);
    return true;
  };
}
