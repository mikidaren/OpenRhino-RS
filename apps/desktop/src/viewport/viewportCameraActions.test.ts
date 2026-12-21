import {expect,it} from "vitest";
import {OrthographicCamera,PerspectiveCamera,Vector3} from "three";
import {OrbitControls} from "three/examples/jsm/controls/OrbitControls.js";
import type {PaneState} from "./cameraController";
import {createViewportCameraHistory,zoomCameraWindow} from "./viewportCameraActions";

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
