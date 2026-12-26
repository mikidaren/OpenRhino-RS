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

/** Empty intersection has no drawable: certify an actual onscreen render
 * after hiding its originals, without fabricating pickup geometry. */
function emptyFrameProof(renderer:THREE.WebGLRenderer,camera:THREE.Camera,owned:()=>boolean){
  if(renderer.getRenderTarget()||!owned())return;
  const canvas=renderer.domElement,gl=renderer.getContext();
  if(!canvas?.isConnected||!canvas.width||!canvas.height||gl.isContextLost())return;
  const {x,y,width,height}=canvas.getBoundingClientRect(),w=canvas.width,h=canvas.height;
  const world=camera.matrixWorld.clone(),projection=camera.projectionMatrix.clone();
  const position=camera.position.clone(),rotation=camera.quaternion.clone();
  if(width<=0||height<=0)return;
  const current=()=>{
    if(!owned()||!canvas.isConnected||gl.isContextLost()||canvas.ownerDocument.visibilityState==="hidden"||
      canvas.width!==w||canvas.height!==h||!position.equals(camera.position)||!rotation.equals(camera.quaternion)||
      !world.equals(camera.matrixWorld)||!projection.equals(camera.projectionMatrix))return false;
    const r=canvas.getBoundingClientRect();return r.x===x&&r.y===y&&r.width===width&&r.height===height;
  };
  return current()?current:undefined;
}

/** Native replacement residents are non-pickable. A commit may only use a
 * still-current complete output draw and the exact set of masked originals. */
export function mountExactUnionReplacementV2(scene:THREE.Scene|null,display:KernelReadDisplay|null,
    view:KernelReadProjectionV2|undefined,overlay:ExactUnionReplacementV2|undefined,invalidate:()=>void){
  if(!scene||!display||!view||!overlay)return;
  const {lease,projection}=overlay,{unionOperands,documentId,revision,outputs}=lease;
  const native=lease.maskedIds!==undefined,masked=lease.maskedIds??unionOperands;
  const ids=outputs.map(o=>o.id),expected=new Set(ids),caches=new Map(projection.caches.map(c=>[c.bodyId,c]));
  if(view.documentId!==documentId||view.revision!==revision||(!native&&view.documentGraph)||
     projection.documentId!==documentId||projection.revision!==revision||projection.documentGraph||
     projection.unavailable.length||projection.caches.length!==outputs.length||projection.curveCaches?.length||projection.pointCaches?.length||
     expected.size!==outputs.length||caches.size!==expected.size||outputs.some(o=>o.kind!=="body"||!caches.has(o.id))||
     masked.some(id=>!unionOperands.includes(id))||(!native&&(outputs.length!==1||ids[0]!==unionOperands[0])))return;
  const surface=new THREE.MeshStandardMaterial({color:0x1e90ff,transparent:true,opacity:0.68,depthWrite:false,
    polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1,side:THREE.DoubleSide});
  const wire=new THREE.LineBasicMaterial({color:0x8ff6ff});
  type Resident=NonNullable<ReturnType<typeof buildKernelViewportResidentV2>>;
  const residents=new Map<string,Resident>();
  const disposeResidents=()=>{
    for(const resident of residents.values()){
      resident.surface.onBeforeRender=resident.surface.onAfterRender=()=>{};
      resident.dispose();
    }
    surface.dispose();wire.dispose();
  };
  for(const id of ids){
    const resident=buildKernelViewportResidentV2(caches.get(id)!,surface,wire);
    if(!resident){disposeResidents();return;}
    resident.surface.raycast=()=>{};resident.wire.raycast=()=>{};
    residents.set(id,resident);
  }
  let deadline:ReturnType<typeof setTimeout>|undefined,interval:ReturnType<typeof setInterval>|undefined;
  let live=true,frame:typeof scene.onAfterRender|undefined,accepted=false;
  const watches:ReturnType<typeof watchUnionVisibleSamplesV2>[]=[];
  const proofs=new Map<string,()=>boolean>();
  const oldFrame=scene.onAfterRender;
  const cleanup=():void=>{
    if(!live)return;live=false;
    for(const watch of watches)watch.dispose();
    if(deadline!==undefined)clearTimeout(deadline);
    if(interval!==undefined)clearInterval(interval);
    if(frame&&scene.onAfterRender===frame)scene.onAfterRender=oldFrame;
    disposeResidents();mask?.restore();invalidate();
  };
  const retired=()=>{cleanup();overlay.retired();};
  // A Split cutter or another untouched operand is not an output. Keep it in
  // its true position as visible context while allowing each enclosed output
  // to establish independent depth-sample proof.
  const retained=native?unionOperands.filter(id=>!masked.includes(id)):[];
  const mask=display.maskUnionReplacementV2(view,masked,retired,native,retained);
  if(!mask){
    disposeResidents();
    queueMicrotask(()=>overlay.retired(native?"Could not display the source solids. Check their visibility and try again.":
      "Cannot mask all source solids in this display. Use opaque shaded mode without clipping."));return;
  }
  surface.clippingPlanes=wire.clippingPlanes=mask.planes??null;
  function accept(proof:()=>boolean){
    if(accepted||!proof())return;
    accepted=true;if(deadline!==undefined)clearTimeout(deadline);
    overlay!.rendered(ids,mask!.maskedIds,projection,proof);
  }
  deadline=setTimeout(()=>{cleanup();overlay.retired("No visible replacement could be verified. Check the view and try again.");},8000);
  for(const [id,resident] of residents){
    scene.add(resident.root);
    const owned=()=>live&&resident.root.parent===scene&&resident.root.visible&&resident.surface.visible&&mask.current();
    const watch=watchUnionVisibleSamplesV2(owned,proof=>{
      proofs.set(id,proof);
      if(proofs.size===residents.size)accept(()=>live&&mask.current()&&[...proofs.values()].every(current=>current()));
    },retired,invalidate);
    watches.push(watch);
    resident.surface.onBeforeRender=(renderer,_scene,camera)=>watch.before(renderer,camera);
    resident.surface.onAfterRender=(renderer,_scene,camera)=>watch.after(renderer,camera);
  }
  if(!residents.size){
    frame=function(this:THREE.Scene,renderer,actualScene,camera,...rest){
      oldFrame.call(this,renderer,actualScene,camera,...rest);
      if(accepted||actualScene!==scene)return;
      const proof=emptyFrameProof(renderer,camera,()=>live&&mask.current()&&scene.onAfterRender===frame);
      if(!proof)return;
      queueMicrotask(()=>{
        if(accepted||!proof())return;
        interval=setInterval(()=>{if(!proof())retired();},65);
        accept(proof);
      });
    };
    scene.onAfterRender=frame;
  }
  invalidate();return cleanup;
}
