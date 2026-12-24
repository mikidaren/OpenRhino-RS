import * as THREE from "three";
import {buildKernelViewportResidentV2} from "../app/kernelViewportV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {GripOverlayV2} from "./exactSubGripDragV2";
import type {KernelReadDisplay} from "./kernelReadDisplay";

/** Negative normal displacement is subtractive only for native face edits;
 * a signed edge translation is not a solid volume operation. */
export function exactGripPreviewColorsV2(mode:"offset"|"pull"|"edge"|undefined,distance:number|undefined) {
  return mode!=="edge"&&mode!==undefined&&(distance??0)<0 ? {surface:0xe04135,wire:0xffb2aa} : {surface:0x1e90ff,wire:0x8ff6ff};
}

/** Replace the displayed solid only while its genuine kernel preview is painted.
 * Pick targets and the session document remain the original resident throughout. */
export function mountExactGripPreview(scene:THREE.Scene|null,display:KernelReadDisplay|null,
    view:KernelReadProjectionV2|undefined,overlay:(GripOverlayV2&{mode?:"offset"|"pull"|"edge";distance?:number})|undefined,invalidate:()=>void){
  if(!scene||!overlay||!view)return;
  const mask=display?.maskV2(view,overlay.cache.bodyId);
  if(!mask)return;
  const colors=exactGripPreviewColorsV2(overlay.mode,overlay.distance);
  const surface=new THREE.MeshStandardMaterial({color:colors.surface,transparent:true,opacity:0.68,depthWrite:false,
    polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
  const wire=new THREE.LineBasicMaterial({color:colors.wire});
  const resident=buildKernelViewportResidentV2(overlay.cache,surface,wire);
  if(!resident){surface.dispose();wire.dispose();return;}
  scene.add(resident.root);
  mask.hide();
  resident.surface.onAfterRender=(renderer)=>{
    if(renderer.getRenderTarget())return;
    resident.surface.onAfterRender=()=>{};
    queueMicrotask(overlay.rendered);
  };
  invalidate();
  return ()=>{resident.dispose();surface.dispose();wire.dispose();mask.restore();invalidate();};
}
