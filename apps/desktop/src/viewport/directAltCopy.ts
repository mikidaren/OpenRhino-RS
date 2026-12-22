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
  const clear=()=>{
    if(!active)return;
    preview.clear();cue?.remove();cue=undefined;active=undefined;invalidate();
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
    if(!id||d===undefined||!Number.isFinite(d))return;
    const ray=host.modelRayAt(press.startX,press.startY,press.pane), camera=host.panesRef.current.get(press.pane)?.camera;
    const lease=cb(id);
    if(!ray||!camera||!lease)return;
    const ids=new Set(lease.ids),pickedMeshes=host.recordsRef.current.filter(r=>ids.has(r.id));
    const pickedCurves=host.curveRecordsRef.current.filter(r=>ids.has(r.id));
    if(pickedMeshes.length+pickedCurves.length!==ids.size)return;
    const base=ray.ray.at(d,new THREE.Vector3());
    const plane=new THREE.Plane().setFromNormalAndCoplanarPoint(camera.getWorldDirection(new THREE.Vector3()),base);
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
    const point=ray?.ray.intersectPlane(g.plane,new THREE.Vector3());
    if(!point)return true;
    pivot.position.copy(point);
    preview.show(pivot,g.snapshot);g.moved=true;
    if(!cue){
      cue=document.createElement("span");cue.textContent="+";cue.setAttribute("aria-hidden","true");
      cue.style.cssText="position:fixed;z-index:50;pointer-events:none;color:white;background:#216aba;border-radius:10px;padding:0 5px;font-weight:700";
      wrap.append(cue);
    }
    cue.style.left=event.clientX+10+"px";cue.style.top=event.clientY+8+"px";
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
      if(delta)g.lease.commit(delta);
    }
    return consumed;
  }
  function cancel() {
    const g=active;
    if(!g)return;
    clear(); host.pointerOwner.end("canvas",g.pointerId);host.downInfoRef.current=null;
  }
  return {down,move,finish,cancel};
}
