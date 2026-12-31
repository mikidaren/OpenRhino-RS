import {expect,it} from "vitest";
import * as THREE from "three";
import {createPaneCameras,syncPaneCameraSizes,fitCameraToBounds} from "./cameraController";
import {buildOriginAxes,buildCPlaneGrid} from "./grid";
import {presetDirection} from "./constants";
import {paneRectForPreset} from "./cameraFitting";

function panes(){
  const canvas=Object.assign(new EventTarget(),{style:{},clientWidth:800,clientHeight:600,getRootNode:()=>new EventTarget(),setPointerCapture(){},releasePointerCapture(){}});
  return createPaneCameras(canvas as unknown as HTMLElement,4/3);
}
it("halves the physical origin triad without scaling the grid or translating its origin",()=>{
  const group=buildOriginAxes();
  expect(group.position.toArray()).toEqual([0,0,0]);
  expect(group.scale.toArray()).toEqual([1,1,1]);
  const arrows=group.children as THREE.ArrowHelper[];
  expect(arrows).toHaveLength(3);
  for(const [index,arrow] of arrows.entries()){
    expect(arrow.position.toArray()).toEqual([0,0,0]);
    expect(arrow.line.scale.y+arrow.cone.scale.y).toBe(11);
    expect(arrow.cone.scale.toArray()).toEqual([.8,1.5,.8]);
    const dir=new THREE.Vector3(0,1,0).applyQuaternion(arrow.quaternion);
    const expected=new THREE.Vector3().setComponent(index,1);
    expect(dir.distanceTo(expected)).toBeLessThan(1e-8);
  }
  const grid=buildCPlaneGrid(undefined,false);
  const original=new THREE.GridHelper(140,140).geometry.getAttribute("position");
  const actual=(grid.children[0] as THREE.Mesh).geometry.getAttribute("position");
  for(let i=0;i<original.count;i++){
    expect(new THREE.Vector3().fromBufferAttribute(actual,i*2).distanceTo(new THREE.Vector3().fromBufferAttribute(original,i))).toBeLessThan(1e-7);
  }
});
it("preserves camera target and direction while shrinking blank perspective and every orthographic pane",()=>{
  const result=panes();
  try{
    for(const [preset,pane] of result){
      const {camera,target}=pane;
      expect(target.toArray()).toEqual([0,0,10]);
      expect(camera.getWorldDirection(new THREE.Vector3()).dot(presetDirection(preset).negate())).toBeCloseTo(1,12);
      if(camera instanceof THREE.PerspectiveCamera){
        expect(camera.fov).toBe(45);
        expect(camera.position.distanceTo(target)).toBeCloseTo(47.5,10);
        // On the target plane, the same 40% viewport-width gesture now spans half the old world distance.
        const old=camera.clone();old.position.copy(target).addScaledVector(presetDirection(preset),95);old.updateMatrixWorld(true);
        const dragLength=(c:THREE.Camera)=>{
          const right=new THREE.Vector3().setFromMatrixColumn(c.matrixWorld,0),plane=new THREE.Plane().setFromNormalAndCoplanarPoint(c.getWorldDirection(new THREE.Vector3()),target);
          const ray=new THREE.Raycaster(),a=new THREE.Vector3(),b=new THREE.Vector3();
          ray.setFromCamera(new THREE.Vector2(-.2,0),c);ray.ray.intersectPlane(plane,a);
          ray.setFromCamera(new THREE.Vector2(.2,0),c);ray.ray.intersectPlane(plane,b);
          return Math.abs(b.sub(a).dot(right));
        };
        camera.updateMatrixWorld(true);
        expect(dragLength(camera)/dragLength(old)).toBeCloseTo(.5,10);
      }else{
        expect(camera.top-camera.bottom).toBe(50);
        expect(camera.position.distanceTo(target)).toBeCloseTo(250,10);
      }
    }
    syncPaneCameraSizes(result,1600,1000,(preset,w,h)=>paneRectForPreset("4view",preset,w,h));
    for(const pane of result.values())if(pane.camera instanceof THREE.OrthographicCamera)expect(pane.camera.top-pane.camera.bottom).toBe(50);
  }finally{result.forEach(p=>p.controls.dispose())}
});
it("does not override a fitted or restored viewport span when resizing four panes",()=>{
  const result=panes();
  try{
    const pane=result.get("top")!, camera=pane.camera as THREE.OrthographicCamera;
    const box=new THREE.Box3(new THREE.Vector3(-40,10,0),new THREE.Vector3(300,200,30));
    fitCameraToBounds(pane,box,true,1.5);
    const fittedHeight=pane.viewHeight,position=camera.position.clone(),target=pane.target.clone();
    expect(fittedHeight).toBeGreaterThan(50);
    const restoredHeight=123;
    pane.viewHeight=restoredHeight;camera.zoom=2.1;
    syncPaneCameraSizes(result,1200,800,(preset,w,h)=>paneRectForPreset("4view",preset,w,h));
    expect(camera.top-camera.bottom).toBe(restoredHeight);
    expect(camera.zoom).toBe(2.1);
    expect(pane.target).toEqual(target);expect(camera.position).toEqual(position);
  }finally{result.forEach(p=>p.controls.dispose())}
});