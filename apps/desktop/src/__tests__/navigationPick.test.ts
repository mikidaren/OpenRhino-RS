import {describe,it,expect} from "vitest";
import * as THREE from "three";
import { applyOrbitSphericalDelta, panCameraByDelta } from "../viewport/cameraController";
import { pickViewKey, shortNavigationClick } from "../viewport/navigationPick";
import { createIceHall } from "../examples/songhuaIceHall";

const pane={left:0,top:0,width:1200,height:800};
const ndc=new THREE.Vector2(0.25,-0.25);
const world=(camera:THREE.Camera)=>{
  camera.updateMatrixWorld();
  const ray=new THREE.Raycaster();
  ray.setFromCamera(ndc,camera);
  return ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0,0,1),0),new THREE.Vector3())!;
};
describe("U4 Move/Copy target at stationary pixel after navigation",()=>{
  it("invalidates a Top zoom even when eye, cursor and target do not move",()=>{
    const camera=new THREE.OrthographicCamera(-12,12,8,-8,0.1,500);
    camera.position.set(0,0,20);
    const before=world(camera), key=pickViewKey(camera,pane);
    expect(before.x).toBeCloseTo(3);expect(before.y).toBeCloseTo(-2);
    camera.zoom=2;camera.updateProjectionMatrix();
    expect(pickViewKey(camera,pane)).not.toEqual(key);
    const after=world(camera);
    expect(after.x).toBeCloseTo(1.5);expect(after.y).toBeCloseTo(-1);
  });
  it("invalidates the same pixel after orbit, pan, dolly or pane reposition in Entry 04",()=>{
    const view=createIceHall().namedViews![3]!;
    const target=new THREE.Vector3(...view.target);
    const camera=new THREE.PerspectiveCamera(45,1.5,.1,5000);
    camera.position.fromArray(view.position);camera.up.set(0,0,1);camera.lookAt(target);
    for(const change of [
      ()=>applyOrbitSphericalDelta(camera,target,32,-13,800),
      ()=>panCameraByDelta(camera,target,-45,26,800),
      ()=>camera.position.lerp(target,0.2),
    ]){
      const before=world(camera),key=pickViewKey(camera,pane);
      expect(pickViewKey(camera,pane)).toBe(key);
      change();
      expect(world(camera).distanceTo(before)).toBeGreaterThan(.01);
      expect(pickViewKey(camera,pane)).not.toBe(key);
    }
    expect(pickViewKey(camera,{...pane,left:25})).not.toBe(pickViewKey(camera,pane));
  });
  it("keeps an out-and-back navigation drag distinct from a short RMB click",()=>{
    const down={navigationDragged:false,ctrlKey:false,shiftKey:false};
    expect(shortNavigationClick(down,3.99)).toBe(true);
    expect(shortNavigationClick(down,4)).toBe(false);
    expect(shortNavigationClick({...down,navigationDragged:true},0)).toBe(false);
    expect(shortNavigationClick({...down,ctrlKey:true},0)).toBe(false);
    expect(shortNavigationClick({...down,shiftKey:true},0)).toBe(false);
  });
});
