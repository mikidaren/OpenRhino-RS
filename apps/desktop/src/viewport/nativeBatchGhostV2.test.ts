import * as THREE from "three";
import {describe,expect,it,vi} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {NativeBatchGhostV2} from "./nativeBatchGhostV2";

const p=(x:number,y:number,z:number)=>({x,y,z});
const view:KernelReadProjectionV2={documentId:"doc",revision:4,undoDepth:1,redoDepth:0,caches:[],unavailable:[]};
const placement={origin:p(5,2,0),x_axis:p(0,1,0),y_axis:p(-1,0,0),normal:p(0,0,1)};
const rendered=()=>vi.fn();
const ghost=(paint:()=>void):NativeBatchGhostV2=>({lease:view,rendered:paint,bodies:[{bodyId:"a",placement,
  positions:[[0,0,0],[1,0,0],[0,1,0]],indices:[0,1,2],normals:[[0,0,1],[0,0,1],[0,0,1]],
  triangleFaceIds:["f"],edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}],
  curves:[{entityId:"c",representation:"line",placement,positions:[[0,0,0],[2,0,0]]}],
  points:[{entityId:"p",point:p(1e9+.125,5,1)}]});
describe("native multi-output overlay",()=>{
  it("presents transformed Rust output without exposing pick, snap, or committed resident geometry",()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);d.setNativeBatchGhost(view,ghost(rendered()));
    const overlay=d.group.getObjectByName("exact-native-batch-preview")!;
    expect(overlay.children.map(c=>c.name)).toEqual(["preview-body:a","preview-curve:c","preview-point:p"]);
    const line=overlay.children[1],point=overlay.children[2];d.group.updateMatrixWorld(true);
    expect(line.localToWorld(new THREE.Vector3(2,0,0)).toArray()).toEqual([5,4,0]);
    expect(point.getWorldPosition(new THREE.Vector3()).toArray()).toEqual([1e9+.125,5,1]);
    const ray=new THREE.Raycaster(new THREE.Vector3(5,2,5),new THREE.Vector3(0,0,-1));
    expect(ray.intersectObject(overlay,true)).toEqual([]);
    expect(d.isExactVisibleV2(view,"a")).toBe(false);expect(d.pointDisplay.object("p")).toBeUndefined();
    expect(d.selectedBodyBoundsV2(view,"a")).toBeNull();expect(view.caches).toEqual([]);
    const material=(line as THREE.Line).material as THREE.Material;
    d.clip([new THREE.Plane(new THREE.Vector3(1,0,0),1)]);expect(material.clippingPlanes).toHaveLength(1);
    const freed=vi.fn();(line as THREE.Line).geometry.addEventListener("dispose",freed);
    d.setNativeBatchGhost(view,{...ghost(rendered()),lease:{...view,revision:3}});
    expect(d.group.getObjectByName(overlay.name)).toBeUndefined();expect(freed).toHaveBeenCalledTimes(1);
    d.dispose();
  });
  it("retires queued screen acknowledgements with their overlay and never counts scratch rendering",async()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);
    const screen=(r:THREE.Object3D,target:unknown)=>(r.onAfterRender as Function)({getRenderTarget:()=>target});
    const a=rendered(),b=rendered();d.setNativeBatchGhost(view,ghost(a));
    const old=d.group.getObjectByName("preview-curve:c")!;
    screen(old,{});await Promise.resolve();expect(a).not.toHaveBeenCalled();
    screen(old,null);d.setNativeBatchGhost(view,ghost(b));await Promise.resolve();expect(a).not.toHaveBeenCalled();
    const next=d.group.getObjectByName("preview-point:p")!;
    screen(next,null);screen(next,null);await Promise.resolve();expect(b).toHaveBeenCalledTimes(1);
    d.sync(undefined,{...view,revision:5});expect(d.group.getObjectByName("exact-native-batch-preview")).toBeUndefined();
    d.dispose();
  });
});
