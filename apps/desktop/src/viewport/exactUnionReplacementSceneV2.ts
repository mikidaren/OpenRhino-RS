import {watchUnionVisibleSamplesV2} from "./unionVisibleSamplesV2";
import * as THREE from "three";
import type {ExactUnionPreviewLeaseV2} from "../app/exactAuthoringV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {buildKernelViewportResidentV2} from "../app/kernelViewportV2";
import type {KernelReadDisplay} from "./kernelReadDisplay";

export type ExactUnionReplacementV2=Readonly<{
  lease:ExactUnionPreviewLeaseV2;projection:KernelReadProjectionV2;
  rendered(ids:readonly string[],masked:readonly string[],projection:KernelReadProjectionV2,maskCurrent:()=>boolean):void;
  retired(reason?:string):void;
}>;
/** Separate, non-pickable renderer resident for the native survivor. The
 * original body IDs are hidden only while this exact frame owns the mask. */
export function mountExactUnionReplacementV2(scene:THREE.Scene|null,display:KernelReadDisplay|null,
    view:KernelReadProjectionV2|undefined,overlay:ExactUnionReplacementV2|undefined,invalidate:()=>void){
  if(!scene||!display||!view||!overlay)return;
  const {lease,projection}=overlay,{unionOperands,documentId,revision,outputs}=lease;
  if(view.documentId!==documentId||view.revision!==revision||view.documentGraph||
     projection.documentId!==documentId||projection.revision!==revision||projection.documentGraph||
     projection.unavailable.length||projection.caches.length!==1||projection.curveCaches?.length||projection.pointCaches?.length||
     outputs.length!==1||outputs[0].kind!=="body"||outputs[0].id!==unionOperands[0]||
     projection.caches[0].bodyId!==unionOperands[0])return;
  const surface=new THREE.MeshStandardMaterial({color:0x1e90ff,transparent:true,opacity:0.68,depthWrite:false,
    polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
  const wire=new THREE.LineBasicMaterial({color:0x8ff6ff});
  const resident=buildKernelViewportResidentV2(projection.caches[0],surface,wire);
  if(!resident){surface.dispose();wire.dispose();return;}
  resident.surface.raycast=()=>{};resident.wire.raycast=()=>{};
  let deadline:ReturnType<typeof setTimeout>|undefined;
  let live=true,watch:ReturnType<typeof watchUnionVisibleSamplesV2>|undefined;
  const cleanup=():void=>{
    if(!live)return;live=false;watch?.dispose();if(deadline!==undefined)clearTimeout(deadline);
    resident.surface.onBeforeRender=resident.surface.onAfterRender=()=>{};
    resident.dispose();surface.dispose();wire.dispose();mask?.restore();invalidate();
  };
  const retired=()=>{cleanup();overlay.retired();};
  const mask=display.maskUnionReplacementV2(view,unionOperands,retired);
  if(!mask){
    resident.dispose();surface.dispose();wire.dispose();
    queueMicrotask(()=>overlay.retired("Cannot mask all source solids in this display. Use opaque shaded mode without clipping."));return;
  }
  const owned=()=>live&&resident.root.parent===scene&&resident.root.visible&&resident.surface.visible&&mask.current();
  scene.add(resident.root);
  deadline=setTimeout(()=>{cleanup();overlay.retired("No visible replacement could be verified. Check the view and try again.");},8000);
  watch=watchUnionVisibleSamplesV2(owned,proof=>{
    if(deadline!==undefined)clearTimeout(deadline);
    overlay.rendered([unionOperands[0]],mask.maskedIds,projection,proof);
  },retired,invalidate);
  resident.surface.onBeforeRender=(renderer,_scene,camera)=>watch?.before(renderer,camera);
  resident.surface.onAfterRender=(renderer,_scene,camera)=>watch?.after(renderer,camera);
  invalidate();return cleanup;
}
