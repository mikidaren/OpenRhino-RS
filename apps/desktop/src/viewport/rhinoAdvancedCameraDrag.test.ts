import * as THREE from "three";
import {OrbitControls} from "three/examples/jsm/controls/OrbitControls.js";
import {describe,expect,it} from "vitest";
import type {PaneState} from "./cameraController";
import {beginRhinoAdvancedCameraDrag,rhinoAdvancedCameraDragKind} from "./rhinoAdvancedCameraDrag";

const origin={x:360,y:180,left:0,width:800,height:400};
const chord={button:2,ctrlKey:false,shiftKey:false,altKey:false,metaKey:false};
function createPane(perspective:boolean):PaneState {
  const camera=perspective?new THREE.PerspectiveCamera(45,2,.1,100):
    new THREE.OrthographicCamera(-20,20,10,-10,.1,100);
  const target=new THREE.Vector3(3,2,1), controls=new OrbitControls(camera);
  camera.position.copy(target).add(new THREE.Vector3(0,0,10));
  controls.target.copy(target);
  camera.lookAt(target);
  camera.updateMatrixWorld();
  return {camera,target,controls,preset:perspective?"perspective":"top",viewHeight:20};
}
const direction=(p:PaneState)=>p.camera.getWorldDirection(new THREE.Vector3());
const elevation=(p:PaneState)=>direction(p).y;

describe("official Rhino right-button camera gestures",()=>{
  it("claims only the exact Rhino right-button combinations for the listed projection",()=>{
    const perspective=createPane(true),parallel=createPane(false);
    const mode=(flags:Partial<typeof chord>,p=perspective)=>rhinoAdvancedCameraDragKind({...chord,...flags},p);
    expect(mode({})).toBeUndefined();
    expect(mode({ctrlKey:true})).toBeUndefined();
    expect(mode({altKey:true})).toBeUndefined();
    expect(mode({shiftKey:true})).toBeUndefined();
    expect(mode({ctrlKey:true,shiftKey:true})).toBeUndefined();
    expect(mode({ctrlKey:true,shiftKey:true},parallel)).toBe("parallelOrbit");
    expect(mode({ctrlKey:true,altKey:true})).toBe("rotateCamera");
    expect(mode({shiftKey:true,altKey:true},parallel)).toBe("tiltView");
    expect(mode({ctrlKey:true,shiftKey:true,altKey:true},parallel)).toBeUndefined();
    expect(mode({ctrlKey:true,shiftKey:true,altKey:true})).toBe("lens");
    expect(mode({ctrlKey:true,altKey:true,metaKey:true})).toBeUndefined();
    expect(mode({button:1,ctrlKey:true,altKey:true})).toBeUndefined();
    expect(rhinoAdvancedCameraDragKind({...chord,ctrlKey:true,altKey:true,getModifierState:k=>k==="AltGraph"},perspective)).toBeUndefined();
  });

  it("forces true orbit in a parallel pane, preserving target, radius, zoom, and projection",()=>{
    const p=createPane(false), pos=p.camera.position.clone(), center=p.target.clone(), projection=p.camera.projectionMatrix.clone();
    const drag=beginRhinoAdvancedCameraDrag("parallelOrbit",p,origin)!;
    drag.update(438,235,true);
    expect(p.camera.position.distanceTo(pos)).toBeGreaterThan(1);
    expect(p.target).toEqual(center);
    expect(p.controls.target).toEqual(center);
    expect(p.camera.position.distanceTo(center)).toBeCloseTo(pos.distanceTo(center),12);
    expect(p.camera.projectionMatrix).toEqual(projection);
    expect(direction(p).distanceTo(center.sub(p.camera.position).normalize())).toBeLessThan(1e-10);
  });

  it("rotates the target from a fixed eye and supports the post-start Shift direction lock",()=>{
    const p=createPane(true), pos=p.camera.position.clone(), center=p.target.clone(), projection=p.camera.projectionMatrix.clone();
    const drag=beginRhinoAdvancedCameraDrag("rotateCamera",p,origin)!;
    drag.update(440,210);
    expect(Math.abs(elevation(p))).toBeGreaterThan(.1);
    expect(p.target.distanceTo(center)).toBeGreaterThan(1);
    expect(p.camera.position).toEqual(pos);
    expect(p.controls.target).toEqual(p.target);
    expect(p.target.distanceTo(pos)).toBeCloseTo(center.distanceTo(pos),12);
    expect(p.camera.projectionMatrix).toEqual(projection);
    drag.update(440,210,true);
    expect(elevation(p)).toBeCloseTo(0,12);
    expect(direction(p).distanceTo(p.target.clone().sub(pos).normalize())).toBeLessThan(1e-10);
    p.controls.update();
    expect(p.camera.position.distanceTo(pos)).toBeLessThan(1e-10);
  });

  it("rolls about the camera-target axis and snaps to five-degree increments only near a pane edge",()=>{
    const p=createPane(false), pos=p.camera.position.clone(), target=p.target.clone(), forward=direction(p);
    const rotation=p.camera.quaternion.clone();
    const drag=beginRhinoAdvancedCameraDrag("tiltView",p,{...origin,left:200})!;
    drag.update(400,194);
    const actual=p.camera.quaternion.angleTo(rotation);
    expect(actual).toBeGreaterThan(.1);
    expect(THREE.MathUtils.radToDeg(actual)/5).not.toBeCloseTo(Math.round(THREE.MathUtils.radToDeg(actual)/5),4);
    drag.update(990,194);
    const snapped=THREE.MathUtils.radToDeg(p.camera.quaternion.angleTo(rotation))/5;
    expect(snapped).toBeCloseTo(Math.round(snapped),10);
    expect(direction(p).distanceTo(forward)).toBeLessThan(1e-10);
    expect(p.camera.position).toEqual(pos);
    expect(p.target).toEqual(target);
    const rolled=p.camera.quaternion.clone();
    p.controls.update();
    expect(Math.abs(p.camera.quaternion.dot(rolled))).toBeCloseTo(1,12);
  });

  it("adjusts only perspective focal length and emits an accurate live millimeter readout",()=>{
    const p=createPane(true), camera=p.camera as THREE.PerspectiveCamera;
    camera.setFocalLength(50);
    const pos=camera.position.clone(), target=p.target.clone(), rotation=camera.quaternion.clone();
    const drag=beginRhinoAdvancedCameraDrag("lens",p,origin)!;
    const up=drag.update(350,100)?.focalLengthMm;
    expect(up).toBeGreaterThan(50);
    expect(up).toBeCloseTo(camera.getFocalLength(),10);
    const down=drag.update(350,270)?.focalLengthMm;
    expect(down).toBeLessThan(50);
    expect(down).toBeCloseTo(camera.getFocalLength(),10);
    expect(camera.position).toEqual(pos);
    expect(p.target).toEqual(target);
    expect(camera.quaternion.equals(rotation)).toBe(true);
    expect(beginRhinoAdvancedCameraDrag("lens",createPane(false),origin)).toBeUndefined();
  });

  it("restores the pose on cancel and ignores invalid or retired samples",()=>{
    const p=createPane(true),camera=p.camera as THREE.PerspectiveCamera;
    const pos=camera.position.clone(), target=p.target.clone(), rotation=camera.quaternion.clone(), up=camera.up.clone(), fov=camera.fov;
    const drag=beginRhinoAdvancedCameraDrag("rotateCamera",p,origin)!;
    expect(drag.update(NaN,150)).toBeUndefined();
    expect(direction(p).distanceTo(target.clone().sub(pos).normalize())).toBeLessThan(1e-10);
    drag.update(500,50);
    drag.restore();
    expect(drag.update(500,50)).toBeUndefined();
    expect(camera.position).toEqual(pos);
    expect(camera.quaternion.equals(rotation)).toBe(true);
    expect(camera.up).toEqual(up);
    expect(p.target).toEqual(target);
    expect(p.controls.target).toEqual(target);
    const lens=beginRhinoAdvancedCameraDrag("lens",p,origin)!;
    lens.update(500,40);
    lens.restore();
    expect(camera.fov).toBe(fov);
    expect(beginRhinoAdvancedCameraDrag("tiltView",p,{...origin,height:0})).toBeUndefined();
  });
});
