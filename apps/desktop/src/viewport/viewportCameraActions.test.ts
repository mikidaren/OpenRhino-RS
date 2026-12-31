import {expect,it} from "vitest";
import {OrthographicCamera,PerspectiveCamera,Vector3} from "three";
import {OrbitControls} from "three/examples/jsm/controls/OrbitControls.js";
import type {PaneState} from "./cameraController";
import {applyRhinoCameraKey} from "./rhinoCameraKeys";
import {createViewportCameraHistory,installViewportCameraActions,zoomCameraWindow} from "./viewportCameraActions";

const rectangle={left:100,top:50,width:800,height:600};
function fixture(preset:PaneState["preset"]="front"):PaneState{
  const camera=preset==="perspective"?new PerspectiveCamera(50,4/3,.01,1000):new OrthographicCamera(-8,8,6,-6,.01,1000);
  camera.position.set(0,0,30);
  const controls=new OrbitControls(camera,null as unknown as HTMLElement);
  controls.target.set(0,0,0);controls.update();camera.updateMatrixWorld();
  return {preset,camera,controls,target:controls.target.clone(),viewHeight:12};
}
const pose=(p:PaneState)=>({position:p.camera.position.toArray(),target:p.controls.target.toArray(),
  rotation:p.camera.quaternion.toArray(),zoom:p.camera.zoom,
  fov:p.camera instanceof PerspectiveCamera?p.camera.fov:undefined,viewHeight:p.viewHeight});
const near=(a:number[],b:number[])=>a.forEach((x,i)=>expect(x).toBeCloseTo(b[i],8));

it("restores actual orthographic and perspective poses independently, not just preset names",()=>{
  const front=fixture(),perspective=fixture("perspective"),h=createViewportCameraHistory();
  const a=pose(front),b=pose(perspective);
  const endFront=h.begin(front);
  front.camera.zoom=2;front.camera.position.x=3;front.controls.target.set(3,1,0);front.controls.update();
  expect(endFront()).toBe(true);
  const a2=pose(front);
  const endPerspective=h.begin(perspective);
  perspective.camera.position.set(2,10,50);perspective.controls.target.set(2,3,1);
  if(perspective.camera instanceof PerspectiveCamera)perspective.camera.fov=35;
  perspective.controls.update();expect(endPerspective()).toBe(true);
  const b2=pose(perspective);
  expect(h.undo(front)).toBe(true);expect(pose(front)).toEqual(a);expect(pose(perspective)).toEqual(b2);
  expect(h.undo(perspective)).toBe(true);near(pose(perspective).rotation,b.rotation);expect(pose(perspective).fov).toBe(b.fov);
  expect(h.redo(front)).toBe(true);expect(pose(front)).toEqual(a2);
  expect(h.redo(perspective)).toBe(true);near(pose(perspective).position,b2.position);expect(pose(perspective).fov).toBe(35);
});

it("does not create history for a no-op and clears redo only on a fresh actual change",()=>{
  const p=fixture(),h=createViewportCameraHistory();
  expect(h.begin(p)()).toBe(false);expect(h.undo(p)).toBe(false);
  const first=h.begin(p);p.camera.zoom=2;expect(first()).toBe(true);
  expect(h.undo(p)).toBe(true);expect(h.begin(p)()).toBe(false);expect(h.redo(p)).toBe(true);
  expect(h.undo(p)).toBe(true);
  const next=h.begin(p);p.camera.zoom=1.5;expect(next()).toBe(true);
  expect(h.redo(p)).toBe(false);expect(h.undo(fixture())).toBe(false);
});

it.each(["front","perspective"] as const)("ZoomWindow fits a true %s cropped view and history reverses it",kind=>{
  const p=fixture(kind),h=createViewportCameraHistory(),before=pose(p);
  const ndcDepth=new Vector3().project(p.camera).z;
  const chosenCenter=new Vector3(.25,0,ndcDepth).unproject(p.camera);
  const end=h.begin(p);
  expect(zoomCameraWindow(p,rectangle,{x:400,y:200},{x:800,y:500})).toBe(true);
  near(p.controls.target.toArray(),chosenCenter.toArray());
  near(chosenCenter.clone().project(p.camera).toArray().slice(0,2),[0,0]);
  if(p.camera instanceof OrthographicCamera)expect(p.camera.zoom).toBe(2);
  else expect(p.camera.position.distanceTo(p.controls.target)).toBeCloseTo(15);
  expect(end()).toBe(true);expect(h.undo(p)).toBe(true);
  near(pose(p).position,before.position);near(pose(p).target,before.target);
  expect(p.camera.zoom).toBe(before.zoom);
});

it("rejects empty/tiny crop windows without touching the live camera",()=>{
  const p=fixture("perspective"),before=pose(p);
  expect(zoomCameraWindow(p,rectangle,{x:420,y:240},{x:421,y:500})).toBe(false);
  expect(pose(p)).toEqual(before);
});

it("uses screen-relative arrow movement and only orbits an unmodified perspective view",()=>{
  const p=fixture("perspective"), front=fixture(), before=pose(p), orthoBefore=pose(front);
  const orbit=p.camera.position.distanceTo(p.controls.target);
  expect(applyRhinoCameraKey(p,"rotateUp")).toMatchObject({changed:true});
  expect(p.camera.position.y).toBeGreaterThan(0);
  expect(p.camera.position.distanceTo(p.controls.target)).toBeCloseTo(orbit,8);
  expect(p.controls.target.toArray()).toEqual(before.target);

  const facing=p.camera.getWorldDirection(new Vector3()), oldTarget=p.controls.target.clone(),oldPosition=p.camera.position.clone();
  expect(applyRhinoCameraKey(p,"panLeft")).toMatchObject({changed:true});
  near(p.camera.getWorldDirection(new Vector3()).toArray(),facing.toArray());
  near(p.controls.target.clone().sub(oldTarget).toArray(),p.camera.position.clone().sub(oldPosition).toArray());
  expect(p.controls.target.x).toBeLessThan(0);

  expect(applyRhinoCameraKey(front,"rotateLeft")).toMatchObject({changed:true});
  near(pose(front).rotation,orthoBefore.rotation);
  expect(front.controls.target.x).toBeLessThan(0);
});

it("separates center zoom, perspective forward pan and lens length and preserves clipping",()=>{
  const pane=fixture("perspective"),p=pane.camera as PerspectiveCamera, initial=pose(pane);
  const distance=p.position.distanceTo(pane.controls.target),nearClip=p.near,farClip=p.far;
  const zoom=applyRhinoCameraKey(pane,"zoomIn");
  expect(zoom?.changed).toBe(true);
  expect(p.position.distanceTo(pane.controls.target)).toBeLessThan(distance);
  expect(pane.controls.target.toArray()).toEqual(initial.target);
  const afterZoom=pose(pane);
  const afterZoomDistance=p.position.distanceTo(pane.controls.target);
  const forward=applyRhinoCameraKey(pane,"dollyIn");
  expect(forward?.changed).toBe(true);
  expect(p.position.z).toBeLessThan(afterZoom.position[2]);
  expect(pane.controls.target.z).toBeLessThan(afterZoom.target[2]);
  expect(p.position.distanceTo(pane.controls.target)).toBeCloseTo(afterZoomDistance,8);
  const afterDolly=pose(pane), lens=p.getFocalLength();
  expect(applyRhinoCameraKey(pane,"lensIn")?.focalLengthMm).toBeGreaterThan(lens);
  expect(p.fov).toBeLessThan(initial.fov!);
  near(p.position.toArray(),afterDolly.position);near(pane.controls.target.toArray(),afterDolly.target);
  expect([p.near,p.far]).toEqual([nearClip,farClip]);

  const parallel=fixture(), before=pose(parallel);
  expect(applyRhinoCameraKey(parallel,"dollyIn")).toBeUndefined();
  expect(applyRhinoCameraKey(parallel,"lensOut")).toBeUndefined();
  expect(pose(parallel)).toEqual(before);
  expect(applyRhinoCameraKey(parallel,"zoomIn")?.changed).toBe(true);
  expect(parallel.camera.zoom).toBeGreaterThan(before.zoom);
  expect(pose(parallel).position).toEqual(before.position);
});

it("tilts the view left six degrees counter-clockwise and preserves the eye-target axis",()=>{
  const p=fixture("perspective"),initial=pose(p), screenRight=new Vector3(1,0,0);
  const originalProjection=screenRight.clone().project(p.camera);
  expect(applyRhinoCameraKey(p,"tiltLeft")?.changed).toBe(true);
  const tilted=screenRight.clone().project(p.camera);
  expect(Math.atan2(tilted.y,tilted.x*(p.camera as PerspectiveCamera).aspect)).toBeCloseTo(Math.PI/30,8);
  expect(originalProjection.y).toBeCloseTo(0,8);
  near(pose(p).position,initial.position);near(pose(p).target,initial.target);
  p.controls.update();
  expect(screenRight.clone().project(p.camera).y).toBeGreaterThan(0);
  expect(applyRhinoCameraKey(p,"tiltRight")?.changed).toBe(true);
  near(pose(p).rotation,initial.rotation);
});

it("journals only in the active pane, cycles in view order, forces preset maximize and delegates extents",()=>{
  const top=fixture("top"), perspective=fixture("perspective"), front=fixture("front"), right=fixture("right");
  const panes={top,perspective,front,right}, states=[top,perspective,front,right].map(pose);
  let active=top,quad=true,busy=false;
  const activations:[string,boolean|undefined][]=[],maximized:[string,boolean|undefined][]=[],fit:boolean[]=[];
  const wrap=Object.assign(new EventTarget(),{ownerDocument:{defaultView:null}}) as unknown as HTMLElement;
  const h=createViewportCameraHistory();
  const owner=installViewportCameraActions({wrap,history:h,canvas:()=>undefined,paneAt:()=>active,active:()=>active,rect:()=>rectangle,
    quad:()=>quad,busy:()=>busy,maximize:(preset,force)=>{maximized.push([preset,force]);},activate:(preset,switchSingle)=>{
      activations.push([preset,switchSingle]); active=panes[preset as keyof typeof panes];
    },invalidate:()=>{},fitExtents:all=>{fit.push(all);return true;}});
  expect(owner.run("nextPane")).toBe(true);expect(owner.run("nextPane")).toBe(true);expect(owner.run("previousPane")).toBe(true);
  expect(activations).toEqual([["perspective",false],["front",false],["perspective",false]]);
  expect(owner.run("rotateRight")).toBe(true);expect(pose(perspective)).not.toEqual(states[1]);
  expect([top,front,right].map(pose)).toEqual([states[0],states[2],states[3]]);
  expect(owner.run("undoView")).toBe(true);near(pose(perspective).position,states[1]!.position);
  expect(owner.run("redoView")).toBe(true);expect(pose(perspective)).not.toEqual(states[1]);
  expect(owner.run("zoomAllExtents")).toBe(true);expect(owner.run("zoomExtents")).toBe(true);
  expect(fit).toEqual([true,false]);
  expect(owner.run("maximizeTop")).toBe(true);expect(owner.run("maximize")).toBe(true);
  expect(maximized).toEqual([["top",true],["perspective",undefined]]);
  quad=false;expect(owner.run("nextPane")).toBe(true);expect(activations[activations.length-1]).toEqual(["front",true]);
  busy=true;expect(owner.run("rotateLeft")).toBe(false);
  owner.dispose();
});

it("owns advanced right drags by pointer, records one undo and rolls back on cancellation",()=>{
  const pane=fixture("perspective"),before=pose(pane);
  const win=new EventTarget();
  const wrap=Object.assign(new EventTarget(),{ownerDocument:{defaultView:win},
    getBoundingClientRect:()=>({left:0,top:0})}) as unknown as HTMLElement;
  let capture:number|null=null,invalidations=0,profile:"rhino"|"sketchup"="rhino";
  const focal:(number|null)[]=[];
  const canvas={setPointerCapture(id:number){capture=id;},releasePointerCapture(){capture=null;},
    focus(){}} as unknown as HTMLCanvasElement;
  const rectangle={left:0,top:0,width:800,height:600};
  const actions=installViewportCameraActions({wrap,canvas:()=>canvas,active:()=>pane,paneAt:()=>pane,rect:()=>rectangle,
    quad:()=>false,maximize:()=>{},activate:()=>{},history:createViewportCameraHistory(),busy:()=>false,
    profile:()=>profile,invalidate:()=>{invalidations++;},focalLength:mm=>focal.push(mm)});
  const event=(type:string,fields:Record<string,unknown>={})=>{
    const ev=Object.assign(new Event(type,{cancelable:true}),{
      pointerId:42,pointerType:"mouse",isPrimary:true,button:2,buttons:2,ctrlKey:true,shiftKey:true,
      altKey:true,metaKey:false,clientX:320,clientY:310,...fields,
    });
    Object.defineProperty(ev,"target",{value:canvas});
    win.dispatchEvent(ev);
    return ev.defaultPrevented;
  };
  profile="sketchup";expect(event("pointerdown")).toBe(false);expect(capture).toBeNull();
  event("pointerup",{buttons:0});
  profile="rhino";expect(event("pointerdown")).toBe(true);expect(capture).toBe(42);
  expect(event("pointermove",{pointerId:30,clientY:225})).toBe(false);
  expect(pose(pane)).toEqual(before);
  expect(event("pointermove",{clientY:225})).toBe(true);
  expect(pose(pane).fov).toBeLessThan(before.fov!);
  expect(focal.some(mm=>typeof mm==="number"&&mm>0)).toBe(true);
  expect(actions.run("zoomIn")).toBe(false);
  expect(event("contextmenu")).toBe(true);
  expect(event("pointerup",{clientY:225,buttons:0})).toBe(true);
  expect(capture).toBeNull();
  expect(focal[focal.length-1]).toBe((pane.camera as PerspectiveCamera).getFocalLength());
  expect(actions.run("undoView")).toBe(true);expect(pose(pane)).toEqual(before);
  expect(actions.run("redoView")).toBe(true);expect(pose(pane).fov).toBeLessThan(before.fov!);
  const saved=pose(pane);
  expect(event("pointerdown")).toBe(true);
  expect(event("pointermove",{clientY:225})).toBe(true);
  expect(event("pointercancel",{clientY:225,buttons:0})).toBe(true);
  expect(pose(pane)).toEqual(saved);expect(capture).toBeNull();expect(focal[focal.length-1]).toBeNull();
  expect(invalidations).toBeGreaterThan(2);
  actions.dispose();
});

it.each(["panTool","lensTool","lookTool"] as const)("activates the SketchUp %s left-drag using the shared camera history",action=>{
  const pane=fixture("perspective"),before=pose(pane),win=new EventTarget();
  const wrap=Object.assign(new EventTarget(),{ownerDocument:{defaultView:win},getBoundingClientRect:()=>({left:0,top:0})}) as unknown as HTMLElement;
  let capture:number|null=null,profile:"rhino"|"sketchup"="sketchup";
  const canvas={setPointerCapture(id:number){capture=id;},releasePointerCapture(){capture=null;},focus(){}} as unknown as HTMLCanvasElement;
  const focal:(number|null)[]=[];
  const actions=installViewportCameraActions({wrap,canvas:()=>canvas,active:()=>pane,paneAt:()=>pane,
    rect:()=>({left:0,top:0,width:800,height:600}),quad:()=>false,maximize:()=>{},activate:()=>{},
    history:createViewportCameraHistory(),busy:()=>false,profile:()=>profile,invalidate:()=>{},focalLength:mm=>focal.push(mm)});
  const event=(type:string,fields:Record<string,unknown>={})=>{
    const ev=Object.assign(new Event(type,{cancelable:true}),{button:0,buttons:1,pointerId:7,pointerType:"mouse",isPrimary:true,
      clientX:320,clientY:310,ctrlKey:false,shiftKey:false,altKey:false,metaKey:false,...fields});
    Object.defineProperty(ev,"target",{value:canvas});win.dispatchEvent(ev);return ev.defaultPrevented;
  };
  // A normal left click remains selection; only an explicit toolbar mode claims it.
  expect(event("pointerdown")).toBe(false);event("pointerup",{buttons:0});
  expect(actions.run(action)).toBe(true);expect(event("pointerdown")).toBe(true);expect(capture).toBe(7);
  expect(event("pointermove",{clientX:380,clientY:220})).toBe(true);
  const moved=pose(pane);
  if(action==="panTool"){
    expect(moved.position).not.toEqual(before.position);near(moved.rotation,before.rotation);
    near(pane.camera.position.clone().sub(new Vector3(...before.position)).toArray(),pane.controls.target.clone().sub(new Vector3(...before.target)).toArray());
    expect(moved.fov).toBe(before.fov);
  }else if(action==="lensTool"){
    expect(moved.fov).toBeLessThan(before.fov!);near(moved.position,before.position);near(moved.target,before.target);
    expect(focal.some(x=>typeof x==="number"&&x>0)).toBe(true);
  }else{
    near(moved.position,before.position);expect(moved.target).not.toEqual(before.target);expect(moved.fov).toBe(before.fov);
  }
  expect(event("pointerup",{clientX:380,clientY:220,buttons:0})).toBe(true);expect(capture).toBeNull();
  expect(actions.run("undoView")).toBe(true);near(pose(pane).position,before.position);near(pose(pane).target,before.target);
  expect(pose(pane).fov).toBe(before.fov);
  // A canceled gesture does not create a document/view edit.
  expect(actions.run(action)).toBe(true);expect(event("pointerdown")).toBe(true);
  event("pointermove",{clientX:390,clientY:240});event("pointercancel",{buttons:0});
  near(pose(pane).position,before.position);near(pose(pane).target,before.target);expect(pose(pane).fov).toBe(before.fov);
  expect(event("pointerdown")).toBe(false);event("pointerup",{buttons:0});
  profile="rhino";expect(actions.run(action)).toBe(false);expect(event("pointerdown")).toBe(false);
  actions.dispose();
});