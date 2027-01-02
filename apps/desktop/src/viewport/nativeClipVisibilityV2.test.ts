import {describe,it,expect} from "vitest";
import * as THREE from "three";
import {visibleNativeClipPrimitiveV2} from "./nativeClipVisibilityV2";
const shape=(positions:number[])=>new THREE.BufferGeometry().setAttribute("position",new THREE.BufferAttribute(new Float64Array(positions),3));
const planes=[new THREE.Plane(new THREE.Vector3(1,0,0),0),new THREE.Plane(new THREE.Vector3(0,1,0),0)];
const world=new THREE.Matrix4();
describe("actual native display visibility through multiple clipping planes",()=>{
 it("retains a real segment crossing the visible quadrant even when both endpoints are outside",()=>{
   expect(visibleNativeClipPrimitiveV2(shape([-1,2,0,2,-1,0]),world,planes,"segment")).toBe(true);
   expect(visibleNativeClipPrimitiveV2(shape([-2,.1,0,.1,-2,0]),world,planes,"segment")).toBe(false);
 });
 it("clips actual face triangles; a world bounding-box overlap alone cannot authorize a root",()=>{
   expect(visibleNativeClipPrimitiveV2(shape([-1,2,0,2,-1,0,2,2,0]),world,planes,"triangle")).toBe(true);
   expect(visibleNativeClipPrimitiveV2(shape([-2,.1,0,.1,-2,0,-2,-2,0]),world,planes,"triangle")).toBe(false);
 });
 it("honors world placement and actual point clipping",()=>{
   const point=shape([0,0,0]);
   expect(visibleNativeClipPrimitiveV2(point,new THREE.Matrix4().makeTranslation(2,3,0),planes,"point")).toBe(true);
   expect(visibleNativeClipPrimitiveV2(point,new THREE.Matrix4().makeTranslation(-2,3,0),planes,"point")).toBe(false);
 });
});
