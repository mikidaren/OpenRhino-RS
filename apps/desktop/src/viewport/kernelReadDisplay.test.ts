import * as THREE from "three";
import {expect,it,vi} from "vitest";
import type {KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";
import {kernelDisplayPick} from "../app/kernelReadProjection";
import {KernelReadDisplay,type KernelViewportBinding} from "./kernelReadDisplay";

const cache:KernelRenderCache={shellId:"opaque-shell",
  positions:[[0,0,0],[2,0,0],[2,2,0],[0,2,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2,0,2,3],triangleFaceIds:["opaque-first","opaque-second"],
  edges:[[0,0,0],[2,0,0],[0,2,0],[0,0,0]],edgeSegmentIds:["opaque-base","opaque-left"]};
function setup() {
  const view:KernelReadProjection={documentId:"rust-only",revision:13,caches:[cache]};
  const display=new KernelReadDisplay(),camera=new THREE.OrthographicCamera(-1,3,3,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const resolve=vi.fn((...args:Parameters<KernelViewportBinding["resolve"]>)=>kernelDisplayPick(view,...args));
  const binding={view,resolve,picked:vi.fn()};
  display.sync(view);
  function ray(x:number,y:number) {
    const r=new THREE.Raycaster();
    r.setFromCamera(new THREE.Vector2((x-1)/2,(y-1)/2),camera);
    return r;
  }
  return {view,display,camera,resolve,binding,ray};
}
it("reads real indexed Three hit ordinals from the exact same cache and document; does not pick a tessellation diagonal",()=>{
  const t=setup();
  expect(t.display.pick(t.binding,t.ray(.65,1.8),t.camera,[],true,.05)?.pick)
    .toEqual({documentId:"rust-only",revision:13,shellId:"opaque-shell",kind:"face",id:"opaque-second"});
  expect(t.resolve).toHaveBeenLastCalledWith(cache,"face",1);
  expect(t.display.pick(t.binding,t.ray(.025,1),t.camera,[],true,.05)?.pick?.id).toBe("opaque-left");
  expect(t.resolve).toHaveBeenLastCalledWith(cache,"edge",1);
  expect(t.display.pick(t.binding,t.ray(1,1),t.camera,[],true,.05)?.pick?.kind).toBe("face");
  expect(t.display.pick(t.binding,t.ray(.01,.01),t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.dispose();
});
it("refuses receipts for stale view, late gesture, mismatched document, or a clipped frame",()=>{
  const t=setup(),r=t.ray(1,.4);
  expect(t.display.pick({...t.binding,view:{...t.view,revision:14}},r,t.camera,[],true,.05)?.pick).toBeUndefined();
  expect(t.display.pick(t.binding,r,t.camera,[],false,.05)?.pick).toBeUndefined();
  expect(t.resolve).not.toHaveBeenCalled();
  const wrong={...t.binding,resolve:()=>({...kernelDisplayPick(t.view,cache,"face",0)!,documentId:"old"})};
  expect(t.display.pick(wrong,r,t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),1)]);
  expect(t.display.pick(t.binding,r,t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.dispose();
});
it("does not reach through a visible ordinary foreground or choose a coincident owner",()=>{
  const t=setup(),r=t.ray(1,.4),mat=new THREE.MeshBasicMaterial(),geo=new THREE.PlaneGeometry(2,2);
  const ordinary=new THREE.Mesh(geo,mat);
  ordinary.position.set(1,1,.4);ordinary.updateMatrixWorld();
  expect(t.display.pick(t.binding,r,t.camera,[ordinary],true,.05)).toBeUndefined();
  ordinary.position.z=0;ordinary.updateMatrixWorld();
  expect(t.display.pick(t.binding,r,t.camera,[ordinary],true,.05)).toEqual({claimed:true});
  ordinary.visible=false;
  expect(t.display.pick(t.binding,r,t.camera,[ordinary],true,.05)?.pick?.id).toBe("opaque-first");
  t.display.sync({...t.view,caches:[cache,{...cache,shellId:"coincident"}]});
  expect(t.display.pick(t.binding,r,t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.dispose();geo.dispose();mat.dispose();
});
