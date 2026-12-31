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
  // A committed projection can publish before the grip confirm promise retires
  // its paint state. Never mask a new resident with the preceding gesture.
  if(overlay.sourceView&&overlay.sourceView!==view)return;
  const caches=[overlay.cache,...(overlay.linked??[])];
  const masks=caches.flatMap(c=>display?.maskV2(view,c.bodyId)??[]);
  if(masks.length!==caches.length)return;
  const colors=exactGripPreviewColorsV2(overlay.mode,overlay.distance);
  const surface=new THREE.MeshStandardMaterial({color:colors.surface,transparent:true,opacity:0.68,depthWrite:false,
    polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
  const wire=new THREE.LineBasicMaterial({color:colors.wire});
  const residents=caches.flatMap(c=>buildKernelViewportResidentV2(c,surface,wire)??[]);
  const remove=()=>{for(const r of residents)r.dispose();surface.dispose();wire.dispose();};
  if(residents.length!==caches.length){remove();return;}
  for(const mask of masks)mask.hide();
  for(const resident of residents)scene.add(resident.root);
  // All linked bodies share this frame. A peer outside the frustum does
  // not receive onAfterRender, so acknowledge on the picked surface.
  const active=residents[0]!.surface;
  active.onAfterRender=(renderer)=>{
    if(renderer.getRenderTarget())return;
    active.onAfterRender=()=>{};
    queueMicrotask(overlay.rendered);
  };
  invalidate();
  return ()=>{remove();for(const mask of masks)mask.restore();invalidate();};
}
