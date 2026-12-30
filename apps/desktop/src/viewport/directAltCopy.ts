import * as THREE from "three";
import type {PointerFlowHost} from "./viewportPointerPorts";
import {createGumballCopyPreview} from "./gumballCopyPreview";
import {buildGumballSnapshot,buildGumballTransformDelta} from "./gumball";
import {isCurrentViewportGesture} from "../rhino/interactionPreference";
import type {DirectOrdinaryCopyLease} from "../app/directOrdinaryCopy";

/** Separate from normal select/marquee and native handle drags; only an
 * Alt press over a proven ordinary object can arm this copy lease. */
export function installDirectAltCopy(host:PointerFlowHost,wrap:HTMLDivElement) {
  const preview=createGumballCopyPreview(), pivot=new THREE.Object3D();
  let active:{press:NonNullable<typeof host.downInfoRef.current>;pointerId:number;lease:DirectOrdinaryCopyLease;
    plane:THREE.Plane;cameraKey:string;snapshot:ReturnType<typeof buildGumballSnapshot>;moved:boolean}|undefined;
  let cue:HTMLSpanElement|undefined;
  const invalidate=()=>host.invalidateDirectAltCopy?.();
  const finiteDelta=(delta:any)=>{
    if(!delta)return true;
    const nums=[... (delta.translate||[]), ...(delta.rotateDeg||[]), ...(delta.scale||[]), ...(delta.pivot||[])];
    if(Array.isArray(delta.scaleMatrix))nums.push(...delta.scaleMatrix);
    if(Array.isArray(delta.worldRotationQuaternion))nums.push(...delta.worldRotationQuaternion);
    return nums.every((n:any)=>typeof n==="number" && Number.isFinite(n));
  };
  const clear=()=>{
    if(!active)return;
    try{preview.clear();}catch{}
    try{cue?.remove();}catch{}
    cue=undefined;active=undefined;invalidate();
  };
  function down(event:PointerEvent){
    const cb=host.callbacksRef.current.onBeginDirectOrdinaryCopy;
    const press=host.downInfoRef.current;
    if(!cb||!press||!event.altKey||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey||
      press.interactionProfile!=="rhino"||press.startedOnGumball||press.startedOnGrip||host.sessionRef.current||
      host.exactBinding.current?.view.pointCaches?.length||host.exactBinding.current?.view.caches.length||host.exactBinding.current?.view.curveCaches?.length)return;
    const {startedOnMeshId:m,startedOnCurveId:c}=press;
    const mesh=(press.pickedMeshDistance??Infinity)<=(press.pickedCurveDistance??Infinity);
    const id=mesh?m:c,d=mesh?press.pickedMeshDistance:press.pickedCurveDistance;
    if(!id||typeof id!=="string"||d===undefined||!Number.isFinite(d))return;
    const ray=host.modelRayAt(press.startX,press.startY,press.pane), camera=host.panesRef.current.get(press.pane)?.camera;
    const lease=cb(id);
    if(!ray||!ray.ray||!camera||!lease||!Array.isArray(lease.ids))return;
    const ids=new Set(lease.ids);
    if(ids.size===0)return;
    const pickedMeshes=host.recordsRef.current.filter(r=>ids.has(r.id));
    const pickedCurves=host.curveRecordsRef.current.filter(r=>ids.has(r.id));
    if(pickedMeshes.length+pickedCurves.length!==ids.size)return;
    const base=ray.ray.at(d,new THREE.Vector3());
    if(!base||!Number.isFinite(base.x+base.y+base.z))return;
    const normal=camera.getWorldDirection(new THREE.Vector3());
    if(!normal||!Number.isFinite(normal.x+normal.y+normal.z)||normal.lengthSq()===0)return;
    const plane=new THREE.Plane().setFromNormalAndCoplanarPoint(normal,base);
    if(!plane||!Number.isFinite(plane.normal.x+plane.normal.y+plane.normal.z+plane.constant))return;
    pivot.position.copy(base);
    active={press,pointerId:event.pointerId,lease,plane,cameraKey:host.pickCameraKey(press.pane),
      snapshot:buildGumballSnapshot({mode:"translate",pivot,pickedMeshes,pickedCurves}),moved:false};
  }
  function move(event:PointerEvent) {
    const g=active;
    if(!g||event.pointerId!==g.pointerId)return false;
    if(!g.lease.current()||!isCurrentViewportGesture(g.press.interactionGeneration)||host.pickCameraKey(g.press.pane)!==g.cameraKey||host.sessionRef.current){
      g.moved=true;preview.clear();cue?.remove();cue=undefined;invalidate();return true;
    }
    if(!g.moved&&Math.hypot(event.clientX-g.press.startX,event.clientY-g.press.startY)<5)return false;
    const ray=host.modelRayAt(event.clientX,event.clientY,g.press.pane);
    const point=ray?.ray?.intersectPlane?.(g.plane,new THREE.Vector3());
    if(!point||!Number.isFinite(point.x+point.y+point.z))return true;
    pivot.position.copy(point);
    try{preview.show(pivot,g.snapshot);}catch{}
    g.moved=true;
    if(!cue){
      cue=document.createElement("span");cue.textContent="+";cue.setAttribute("aria-hidden","true");
      cue.style.cssText="position:fixed;z-index:50;pointer-events:none;color:white;background:#216aba;border-radius:10px;padding:0 5px;font-weight:700";
      try{wrap.append(cue);}catch{}
    }
    if(cue){cue.style.left=event.clientX+10+"px";cue.style.top=event.clientY+8+"px";}
    invalidate();return true;
  }
  function finish(event:PointerEvent,cancelled:boolean) {
    const g=active;
    if(!g||g.pointerId!==event.pointerId)return false;
    if(!cancelled && g.moved)move(event);
    const consumed=g.moved;
    const delta=consumed&&!cancelled&&g.lease.current()&&isCurrentViewportGesture(g.press.interactionGeneration)&&
      host.pickCameraKey(g.press.pane)===g.cameraKey&&!host.sessionRef.current ? buildGumballTransformDelta(g.snapshot,pivot,true):null;
    clear();
    if(consumed) {
      host.pointerOwner.end("canvas",event.pointerId);host.downInfoRef.current=null;
      if(delta && finiteDelta(delta))g.lease.commit(delta);
    }
    return consumed;
  }
  function cancel() {
    const g=active;
    if(!g)return;
    clear(); try{host.pointerOwner.end("canvas",g.pointerId);}catch{};host.downInfoRef.current=null;
  }
  return {down,move,finish,cancel};
}
