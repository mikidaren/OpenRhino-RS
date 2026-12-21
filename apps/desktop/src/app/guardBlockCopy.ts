import { stageBlockPlacement } from "./blockPlacement";
import { restoreBlockLinks, type BlockEditContext } from "./blockTransaction";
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
    const live=read(), selected=new Set(ids);
    if (ids.length && selected.size===ids.length && live && live.ids.length===ids.length &&
        live.ids.every(id=>selected.has(id)) && [...selected].every(id=>!live.unavailable.has(id)) &&
        live.session===start.session && live.revision===start.revision &&
        live.scene.blockInstances===start.scene.blockInstances && live.scene.blocks===start.scene.blocks &&
        live.scene.sceneMeshes===start.scene.sceneMeshes && live.scene.sceneCurves===start.scene.sceneCurves &&
        delta.translate.every(Number.isFinite) && delta.scale.every(s=>s===1) &&
        delta.rotateDeg.every(a=>a===0) && !delta.scaleMatrix) {
      const {blocks,blockInstances,sceneMeshes:meshes}=live.scene;
      const owner=blockInstances.find(inst=>inst.objectIds.length===selected.size &&
        inst.objectIds.every(id=>selected.has(id)));
      if (owner) {
        const definition=blocks.find(def=>def.name===owner.blockName);
        const oneMergedMesh = stageBlockPlacement({blocks,blockInstances,meshes},owner.id,
          {...delta,copy:false},live.unavailable).ok;
        const independentSlots = definition && owner.objectIds.length===definition.meshes.length+definition.curves.length;
        if (oneMergedMesh || independentSlots && restoreBlockLinks(live.scene).ok) return;
      }
    }
    reject();
    return false;
  };
}
