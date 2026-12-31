import {useLayoutEffect,useRef,type MutableRefObject} from "react";
import * as THREE from "three";
import type { CameraPreset,ViewportLayout } from "../types/blueprint";
import { FOUR_PRESETS } from "./constants";
import type { PaneState } from "./cameraController";
import type { PaneRect } from "./osnap";
import type {InteractionProfile} from "./interactionProfile";
import {subscribeViewportInteractionTransition} from "../rhino/interactionPreference";
import {beginRhinoAdvancedCameraDrag,rhinoAdvancedCameraDragKind,type RhinoAdvancedCameraDrag,type RhinoAdvancedCameraDragKind} from "./rhinoAdvancedCameraDrag";
import {applyRhinoCameraKey,type RhinoCameraKeyAction} from "./rhinoCameraKeys";

const MAXIMIZE_PRESETS={
  maximizeTop:"top",maximizeFront:"front",maximizeRight:"right",maximizePerspective:"perspective",
} as const satisfies Record<string,CameraPreset>;
type MaximizePresetAction=keyof typeof MAXIMIZE_PRESETS;
export type ViewportCameraAction = "maximize"|"undoView"|"redoView"|"nextPane"|"previousPane"|"zoomWindow"|
  "zoomExtents"|"zoomAllExtents"|"zoomSelected"|"zoomAllSelected"|"panTool"|"lensTool"|"lookTool"|MaximizePresetAction|RhinoCameraKeyAction;
export type ViewportCameraActionPort = (action:ViewportCameraAction)=>boolean;

type View = {
  position:THREE.Vector3; target:THREE.Vector3; up:THREE.Vector3; rotation:THREE.Quaternion;
  zoom:number; viewHeight:number; near:number; far:number; fov?:number;
};
type PaneHistory={undo:View[];redo:View[]};
const MAX_VIEWS=64;
const read=(p:PaneState):View=>({
  position:p.camera.position.clone(),target:p.controls.target.clone(),up:p.camera.up.clone(),
  rotation:p.camera.quaternion.clone(),zoom:p.camera.zoom,viewHeight:p.viewHeight,near:p.camera.near,far:p.camera.far,
  fov:p.camera instanceof THREE.PerspectiveCamera?p.camera.fov:undefined,
});
const same=(a:View,b:View)=>a.position.distanceToSquared(b.position)<1e-18&&a.target.distanceToSquared(b.target)<1e-18&&
  a.up.equals(b.up)&&Math.abs(a.rotation.dot(b.rotation))>=1-1e-12&&
  a.zoom===b.zoom&&a.viewHeight===b.viewHeight&&a.near===b.near&&a.far===b.far&&a.fov===b.fov;
function apply(p:PaneState,v:View){
  const {camera,controls}=p;
  const damping=controls.enableDamping;
  controls.enableDamping=false;
  // Flush an unfinished orbit before applying a saved pose.
  controls.update();
  camera.position.copy(v.position);
  camera.up.copy(v.up);
  p.target.copy(v.target);
  controls.target.copy(v.target);
  camera.zoom=v.zoom;camera.near=v.near;camera.far=v.far;
  if(camera instanceof THREE.PerspectiveCamera&&v.fov!==undefined)camera.fov=v.fov;
  if(camera instanceof THREE.OrthographicCamera&&p.viewHeight!==v.viewHeight){
    const aspect=(camera.right-camera.left)/(camera.top-camera.bottom);
    camera.top=v.viewHeight/2;camera.bottom=-camera.top;
    camera.right=camera.top*aspect;camera.left=-camera.right;
  }
  p.viewHeight=v.viewHeight;
  camera.updateProjectionMatrix();
  controls.update();
  camera.quaternion.copy(v.rotation);camera.updateMatrixWorld();
  controls.enableDamping=damping;
}

export function createViewportCameraHistory(){
  // Pane lifetime owns history; a retired renderer cannot inherit an earlier pose.
  const records=new WeakMap<PaneState,PaneHistory>();
  function history(p:PaneState){
    let h=records.get(p);
    if(!h)records.set(p,h={undo:[],redo:[]});
    return h;
  }
  function begin(p:PaneState){
    const previous=read(p);
    return ()=>{
      if(same(previous,read(p)))return false;
      const h=history(p);
      h.undo.push(previous);
      if(h.undo.length>MAX_VIEWS)h.undo.shift();
      h.redo=[];
      return true;
    };
  }
  function travel(p:PaneState, direction:"undo"|"redo"){
    const h=history(p),v=h[direction].pop();
    if(!v)return false;
    h[direction==="undo"?"redo":"undo"].push(read(p));
    apply(p,v);
    return true;
  }
  return {begin,undo:(p:PaneState)=>travel(p,"undo"),redo:(p:PaneState)=>travel(p,"redo")};
}

const QUAD_CAMERA_ORDER:readonly CameraPreset[]=FOUR_PRESETS;
type Pixel={x:number;y:number};
export function zoomCameraWindow(p:PaneState, view:PaneRect, a:Pixel,b:Pixel):boolean{
  const w=Math.abs(a.x-b.x),h=Math.abs(a.y-b.y),factor=Math.max(w/view.width,h/view.height);
  if(!(w>=5&&h>=5&&factor>0&&factor<.995))return false;
  const {camera,controls}=p;
  camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const before=controls.target.clone(),depth=before.clone().project(camera).z;
  if(!Number.isFinite(depth)||depth<=-1||depth>=1)return false;
  const center=new THREE.Vector3((a.x+b.x-2*view.left)/view.width-1,
    1-(a.y+b.y-2*view.top)/view.height,depth).unproject(camera);
  if(!center.toArray().every(Number.isFinite))return false;
  if(camera instanceof THREE.OrthographicCamera){
    const next=THREE.MathUtils.clamp(camera.zoom/factor,controls.minZoom,controls.maxZoom);
    if(!Number.isFinite(next)||next<=0)return false;
    camera.position.add(center.clone().sub(before));camera.zoom=next;
  }else{
    const back=camera.position.clone().sub(before),distance=back.length();
    if(!(distance>0))return false;
    const next=THREE.MathUtils.clamp(distance*factor,Math.max(camera.near*2,controls.minDistance),controls.maxDistance);
    if(!Number.isFinite(next)||next<=0)return false;
    camera.position.copy(center).addScaledVector(back,next/distance);
  }
  p.target.copy(center);controls.target.copy(center);
  camera.updateProjectionMatrix();controls.update();camera.updateMatrixWorld();
  return true;
}

type History=ReturnType<typeof createViewportCameraHistory>;
type Host={
  wrap:HTMLElement; canvas():HTMLCanvasElement|undefined; paneAt(x:number,y:number):PaneState|undefined;
  active():PaneState|undefined; rect(preset:CameraPreset):PaneRect; quad():boolean;
  busy():boolean; maximize(preset:CameraPreset,force?:boolean):void; activate(preset:CameraPreset,switchSingle?:boolean):void;
  fitExtents?(all:boolean,selected?:boolean):boolean; focalLength?(mm:number|null):void; profile?():InteractionProfile;
  invalidate():void; history:History;
};
export function installViewportCameraActions(h:Host){
  const win=h.wrap.ownerDocument.defaultView;
  let wheel:{pane:PaneState;end:()=>boolean;timer:number}|undefined;
  let drag:{id:number;end:()=>boolean}|undefined;
  type Advanced={id:number;canvas:HTMLCanvasElement;pane:PaneState;client:Pixel;rect:PaneRect;quad:boolean;
    lease:RhinoAdvancedCameraDrag;end:()=>boolean;profile:InteractionProfile;toolbar:boolean;focalLengthMm?:number};
  let advanced:Advanced|undefined;
  let suppressedMenu:{canvas:HTMLCanvasElement;until:number}|undefined;
  let armed=false,armedTool:RhinoAdvancedCameraDragKind|undefined,fence:{pane:PaneState; id:number; from:Pixel; box:HTMLElement}|undefined;
  const flushWheel=()=>{if(wheel){win?.clearTimeout(wheel.timer);wheel.end();wheel=undefined;}};
  const flushDrag=()=>{drag?.end();drag=undefined;};
  const cancelWindow=()=>{const was=armed||!!armedTool;armed=false;armedTool=undefined;fence?.box.remove();fence=undefined;return was;};
  const local=(e:PointerEvent)=>{const r=h.wrap.getBoundingClientRect();return {x:e.clientX-r.left,y:e.clientY-r.top};};
  const limit=(p:Pixel,r:PaneRect)=>({x:Math.min(r.left+r.width,Math.max(r.left,p.x)),y:Math.min(r.top+r.height,Math.max(r.top,p.y))});
  const eat=(ev:Event)=>{ev.preventDefault();ev.stopImmediatePropagation();};
  function advancedLive(a:Advanced){
    const rect=h.rect(a.pane.preset);
    return a.canvas===h.canvas()&&!h.busy()&&a.quad===h.quad()&&(h.profile?.()??"rhino")===a.profile&&
      h.paneAt(a.client.x,a.client.y)===a.pane&&a.rect.left===rect.left&&a.rect.top===rect.top&&
      a.rect.width===rect.width&&a.rect.height===rect.height;
  }
  function endAdvanced(commit:boolean){
    const a=advanced;
    if(!a)return;
    advanced=undefined;
    if(commit)a.end();else a.lease.restore();
    try{a.canvas.releasePointerCapture?.(a.id);}catch{/* Pointer already released by host. */}
    if(!a.toolbar)suppressedMenu={canvas:a.canvas,until:Date.now()+300};
    h.focalLength?.(commit?a.focalLengthMm??null:null);h.invalidate();
  }
  function moveAdvanced(e:PointerEvent){
    const a=advanced;
    if(!a||e.pointerId!==a.id)return false;
    eat(e);
    if(!advancedLive(a)){endAdvanced(false);return true;}
    const {x,y}=local(e),readout=a.lease.update(x,y,e.shiftKey);
    if(readout){
      if(readout.focalLengthMm!==undefined){
        a.focalLengthMm=readout.focalLengthMm;
        h.focalLength?.(a.focalLengthMm);
      }
      h.invalidate();
    }
    return true;
  }
  function beginWheel(e:WheelEvent){
    if(advanced&&e.target===h.canvas()){eat(e);return;}
    if(!win||e.target!==h.canvas()||armed||armedTool||h.busy())return;
    const pane=h.paneAt(e.clientX,e.clientY);if(!pane)return;
    if(wheel?.pane!==pane)flushWheel();
    const end=wheel?.end??h.history.begin(pane);
    if(wheel)win.clearTimeout(wheel.timer);
    wheel={pane,end,timer:win.setTimeout(flushWheel,160)};
  }
  function down(e:PointerEvent){
    const canvas=h.canvas();
    if(!canvas||e.target!==canvas){if(armed||armedTool)cancelWindow();return;}
    if((armed||armedTool)&&e.button===2){cancelWindow();return;}
    if(advanced){eat(e);return;}
    suppressedMenu=undefined;
    if(h.busy()){if(armed||armedTool)cancelWindow();return;}
    const pane=h.paneAt(e.clientX,e.clientY);if(!pane)return;
    const profile=h.profile?.()??"rhino";
    if(!armed&&!drag&&e.pointerType==="mouse"&&e.isPrimary){
      const toolbar=!!armedTool&&profile==="sketchup"&&e.button===0;
      const kind=toolbar?(armedTool==="pan"||pane.camera instanceof THREE.PerspectiveCamera?armedTool:undefined):(!armedTool&&profile==="rhino"?rhinoAdvancedCameraDragKind(e,pane):undefined);
      if(kind){
        const rect=h.rect(pane.preset),p=local(e);
        if(p.x>=rect.left&&p.x<=rect.left+rect.width&&p.y>=rect.top&&p.y<=rect.top+rect.height){
          flushWheel();
          apply(pane,read(pane)); // drain old OrbitControls inertia at the pressed pose
          const lease=beginRhinoAdvancedCameraDrag(kind,pane,{...p,width:rect.width,height:rect.height,left:rect.left});
          if(lease){
            eat(e);
            armedTool=undefined;
            advanced={id:e.pointerId,canvas,pane,rect,quad:h.quad(),client:{x:e.clientX,y:e.clientY},lease,end:h.history.begin(pane),profile,toolbar};
            try{canvas.setPointerCapture?.(e.pointerId);}catch{/* Window capture still tracks releases. */}
            canvas.focus?.({preventScroll:true});
            h.activate(pane.preset);h.focalLength?.(null);return;
          }
        }
      }
    }
    if(armedTool&&e.button===0&&e.isPrimary){cancelWindow();eat(e);return;}
    if(armed&&e.button===0&&e.isPrimary){
      eat(e);const box=h.wrap.ownerDocument.createElement("div");
      box.setAttribute("aria-hidden","true");
      box.style.cssText="position:absolute;pointer-events:none;z-index:20;border:1px solid #38bdf8;background:#38bdf824;box-sizing:border-box";
      h.wrap.appendChild(box);
      fence={pane,id:e.pointerId,from:local(e),box};paint(e);return;
    }
    if(!armed&&!armedTool&&!drag&&(e.button===1||e.button===2)){
      flushWheel();drag={id:e.pointerId,end:h.history.begin(pane)};
    }
  }
  function paint(e:PointerEvent){
    if(moveAdvanced(e))return;
    if(!fence||fence.id!==e.pointerId)return;
    eat(e);const {from,pane,box}=fence,p=limit(local(e),h.rect(pane.preset));
    Object.assign(box.style,{left:Math.min(p.x,from.x)+"px",top:Math.min(p.y,from.y)+"px",
      width:Math.abs(p.x-from.x)+"px",height:Math.abs(p.y-from.y)+"px"});
  }
  function finish(e:PointerEvent){
    if(advanced?.id===e.pointerId){
      eat(e);
      if(e.type!=="pointerup"||!advancedLive(advanced)){endAdvanced(false);return;}
      moveAdvanced(e);endAdvanced(true);return;
    }
    if(fence?.id===e.pointerId){
      eat(e);const {pane,from}=fence;const rect=h.rect(pane.preset),to=limit(local(e),rect);
      cancelWindow();
      if(e.type==="pointerup"&&!h.busy()){
        const end=h.history.begin(pane);
        if(zoomCameraWindow(pane,rect,from,to)){end();h.activate(pane.preset);h.invalidate();}
      }
    }
    if(drag?.id===e.pointerId)flushDrag();
  }
  function blur(){endAdvanced(false);cancelWindow();flushDrag();flushWheel();h.focalLength?.(null);}
  function key(e:KeyboardEvent){
    if(e.key!=="Escape")return;
    if(advanced){endAdvanced(false);eat(e);}
    else if(cancelWindow())eat(e);
  }
  function menu(e:MouseEvent){
    if(e.target===advanced?.canvas||(e.target===suppressedMenu?.canvas&&Date.now()<=suppressedMenu.until))eat(e);
  }
  const unobserve=subscribeViewportInteractionTransition(()=>{endAdvanced(false);cancelWindow();});
  h.wrap.addEventListener("wheel",beginWheel,true);
  win?.addEventListener("pointerdown",down,true);
  win?.addEventListener("pointermove",paint,true);
  win?.addEventListener("pointerup",finish,true);
  win?.addEventListener("pointercancel",finish,true);
  win?.addEventListener("lostpointercapture",finish,true);
  win?.addEventListener("contextmenu",menu,true);
  win?.addEventListener("keydown",key,true);
  win?.addEventListener("blur",blur);
  function presetMaximize(action:ViewportCameraAction):action is MaximizePresetAction{
    return Object.prototype.hasOwnProperty.call(MAXIMIZE_PRESETS,action);
  }
  const run:ViewportCameraActionPort=action=>{
    if(h.busy()||drag||advanced)return false;
    const pane=h.active();if(!pane)return false;
    flushWheel();cancelWindow();
    if(action==="maximize"){h.focalLength?.(null);h.maximize(pane.preset);return true;}
    if(presetMaximize(action)){h.focalLength?.(null);h.maximize(MAXIMIZE_PRESETS[action],true);return true;}
    if(action==="zoomExtents"||action==="zoomAllExtents")return h.fitExtents?.(action==="zoomAllExtents")??false;
    if(action==="zoomSelected"||action==="zoomAllSelected")return h.fitExtents?.(action==="zoomAllSelected",true)??false;
    if(action==="zoomWindow"){armed=true;return true;}
    if(action==="panTool"||action==="lensTool"||action==="lookTool"){
      if((h.profile?.()??"rhino")!=="sketchup"||(action!=="panTool"&&!(pane.camera instanceof THREE.PerspectiveCamera)))return false;
      armedTool=action==="panTool"?"pan":action==="lensTool"?"lens":"rotateCamera";return true;
    }
    if(action==="nextPane"||action==="previousPane"){
      const index=QUAD_CAMERA_ORDER.indexOf(pane.preset),delta=action==="nextPane"?1:-1;
      const next=index===-1?(delta>0?0:QUAD_CAMERA_ORDER.length-1):(index+delta+QUAD_CAMERA_ORDER.length)%QUAD_CAMERA_ORDER.length;
      h.focalLength?.(null);h.activate(QUAD_CAMERA_ORDER[next]!,!h.quad());return true;
    }
    if(action==="undoView"||action==="redoView"){
      if((action==="undoView"?h.history.undo:h.history.redo)(pane)){
        h.focalLength?.(null);h.invalidate();
      }
      return true;
    }
    const end=h.history.begin(pane),result=applyRhinoCameraKey(pane,action);
    if(!result)return false;
    if(result.changed){
      end();h.focalLength?.(result.focalLengthMm??null);h.invalidate();
    }
    return true;
  };
  return {run,cancelWindow,dispose(){
    blur();unobserve();h.wrap.removeEventListener("wheel",beginWheel,true);win?.removeEventListener("pointerdown",down,true);
    win?.removeEventListener("pointermove",paint,true);win?.removeEventListener("pointerup",finish,true);
    win?.removeEventListener("pointercancel",finish,true);win?.removeEventListener("lostpointercapture",finish,true);
    win?.removeEventListener("contextmenu",menu,true);win?.removeEventListener("keydown",key,true);
    win?.removeEventListener("blur",blur);
  }};
}

type HookInputs=Omit<Host,"wrap"|"maximize">&{
  wrap():HTMLElement|null; port?:MutableRefObject<ViewportCameraActionPort|null>;
  selectedPreset():CameraPreset; setPreset(preset:CameraPreset):void; setLayout(layout:ViewportLayout):void;
};
export function useViewportCameraActions(inputs:HookInputs){
  const live=useRef(inputs);live.current=inputs;
  function handleTabDoubleClick(preset:CameraPreset,force=false){
    const h=live.current;
    if(force||h.quad()){h.setPreset(preset);h.setLayout("single");h.activate(preset);}
    else h.setLayout("4view");
  }
  function handlePresetPillDoubleClick(preset:CameraPreset){
    const h=live.current;
    if(!h.quad()&&preset===h.selectedPreset())h.setLayout("4view");
  }
  useLayoutEffect(()=>{
    const {port}=inputs,wrap=inputs.wrap();
    if(!port||!wrap)return;
    const service=installViewportCameraActions({wrap,history:inputs.history,
      canvas:()=>live.current.canvas(),paneAt:(x,y)=>live.current.paneAt(x,y),active:()=>live.current.active(),
      rect:preset=>live.current.rect(preset),quad:()=>live.current.quad(),busy:()=>live.current.busy(),
      maximize:handleTabDoubleClick,activate:(preset,switchSingle)=>{
        const h=live.current;if(switchSingle)h.setPreset(preset);
        h.activate(preset);
      },invalidate:()=>live.current.invalidate(),
      fitExtents:(all,selected)=>live.current.fitExtents?.(all,selected)??false,focalLength:mm=>live.current.focalLength?.(mm),profile:()=>live.current.profile?.()??"rhino",
    });
    port.current=service.run;
    return ()=>{service.dispose();if(port.current===service.run)port.current=null;};
  },[inputs.port,inputs.history]);
  return {handleTabDoubleClick,handlePresetPillDoubleClick};
}
