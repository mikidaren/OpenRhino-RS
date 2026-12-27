import {expect,it,vi} from "vitest";
import * as T from "three";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import type {KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

const lease={documentId:"unit",revision:6};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const cache:KernelRenderCacheV2={bodyId:"box",placement,positions:[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[1,0,1]],
  normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1],[0,1,0]],indices:[0,1,2,0,2,3,1,0,4],
  triangleFaceIds:["floor","floor","wall"],edges:[[0,0,0],[1,0,0],[0,0,0],[0,1,0]],edgeSegmentIds:["floor-x","floor-y"]};
function setup(body=cache) {
  const view={...lease,caches:[body],unavailable:[],undoDepth:0,redoDepth:0};
  const d=new KernelReadDisplay();d.sync(undefined,view);
  const binding={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};
  const root=d.group.children[0],surface=root.children[0] as T.Mesh,wire=root.children[1] as T.LineSegments;
  const camera=new T.OrthographicCamera(-2,2,2,-2,.01,5);camera.position.z=2;camera.updateMatrixWorld();camera.updateProjectionMatrix();
  function hit(x:number,y:number,ordinary:T.Object3D[]=[],radius=.1){
    const r=new T.Raycaster();r.setFromCamera(new T.Vector2(x/2,y/2),camera);
    return d.pickV2(binding,r,camera,ordinary,true,radius)?.pick;
  }
  return {view,d,binding,root,surface,wire,hit};
}
it("draws only the selected face triangles, outer boundary and normal without changing unselected face/wire material",()=>{
  const {view,d,binding,root,surface,wire}=setup(),rest=[surface.material,wire.material];
  const face=binding.resolve(cache,"face",0)!,edge=binding.resolve(cache,"edge",1)!;
  d.setExactSelectionV2(view,face,{bodies:[face],curves:[]},"subObject");
  expect([surface.material,wire.material]).toEqual(rest);
  const mesh=root.getObjectByName("exact-selected-face") as T.Mesh;
  expect(mesh.geometry.getAttribute("position").count).toBe(6);
  const rim=root.getObjectByName("exact-selected-boundary") as T.LineSegments;
  expect(rim.geometry.getAttribute("position").count).toBe(8);
  expect(root.getObjectByName("exact-selected-normal")).toBeDefined();
  const dispose=vi.spyOn(mesh.geometry,"dispose");
  d.setExactSelectionV2(view,edge,undefined,"subObject");
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(root.getObjectByName("exact-selected-face")).toBeUndefined();
  const line=root.getObjectByName("exact-selected-edge") as T.LineSegments;
  expect(Array.from(line.geometry.getAttribute("position").array)).toEqual([0,0,0,0,1,0]);
  d.setExactSelectionV2(view,edge,undefined,"subObject",[face,edge]);
  expect(root.getObjectByName("exact-selected-face")).toBeDefined();
  expect(root.getObjectByName("exact-selected-edge")).toBeDefined();
  d.setExactSelectionV2(view);expect(root.children).toEqual([surface,wire]);d.dispose();
});
it("chooses the nearest visible edge across a corner halo, but rejects distinct owners of the same overlapped segment",()=>{
  const a=setup();expect(a.hit(.045,.009)?.id).toBe("floor-x");expect(a.hit(.009,.045)?.id).toBe("floor-y");a.d.dispose();
  const b=setup({...cache,edges:[[0,0,0],[1,0,0],[.1,0,0],[.9,0,0]],edgeSegmentIds:["long","short"]});
  expect(b.hit(.5,.01)).toBeUndefined();b.d.dispose();
  const c=setup({...cache,edges:[[0,.02,-.05],[1,.02,-.05],[0,0,0],[1,0,0]],edgeSegmentIds:["behind","front"]});
  expect(c.hit(.5,.025)?.id).toBe("front");c.d.dispose();
});

it("uses the bounded edge halo outside the silhouette without stealing foreground or overlapping topology",()=>{
  // 400px across 4 units: this cursor is 2px outside; aperture is 4px.
  const r=setup();
  expect(r.hit(.5,-.02,[],.04)?.id).toBe("floor-x");
  expect(r.hit(.5,-.05,[],.04)).toBeUndefined();
  expect(r.hit(.5,-.02,[],0)).toBeUndefined();
  const occluder=new T.Mesh(new T.PlaneGeometry(.2,.03),new T.MeshBasicMaterial());
  occluder.position.set(.5,-.02,1);occluder.updateMatrixWorld();
  expect(r.hit(.5,-.02,[occluder],.04)).toBeUndefined();
  occluder.position.y=0;occluder.updateMatrixWorld();
  expect(r.hit(.5,-.02,[occluder],.04)).toBeUndefined();
  occluder.geometry.dispose();occluder.material.dispose();r.d.dispose();
  const overlap=setup({...cache,edges:[[0,0,0],[1,0,0],[.1,0,0],[.9,0,0]],edgeSegmentIds:["long","short"]});
  expect(overlap.hit(.5,-.02,[],.04)).toBeUndefined();overlap.d.dispose();
});

it("keeps same-root face and edge local while simultaneously highlighting a different whole-body root",()=>{
  const other:KernelRenderCacheV2={...cache,bodyId:"other",placement:{...placement,origin:{x:4,y:0,z:0}}};
  const view={...lease,caches:[cache,other],unavailable:[],undoDepth:0,redoDepth:0};
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const binding=bindKernelViewportV2(view,()=>view);
  const face=binding.resolve(cache,"face",0)!,edge=binding.resolve(cache,"edge",1)!;
  const sameRoot=binding.resolveBody(cache)!,otherRoot=binding.resolveBody(other)!;
  const source=display.renderSurface("box")!,otherSurface=display.renderSurface("other")!;
  const sourceWire=source.parent!.children.find(o=>o instanceof T.LineSegments) as T.LineSegments;
  const otherWire=otherSurface.parent!.children.find(o=>o instanceof T.LineSegments) as T.LineSegments;
  const original=[source.material,sourceWire.material,otherSurface.material,otherWire.material];
  for(const component of [face,edge]){
    display.setExactSelectionV2(view,component,{bodies:[sameRoot,otherRoot],curves:[]},"subObject");
    expect([source.material,sourceWire.material]).toEqual(original.slice(0,2));
    expect(otherSurface.material).not.toBe(original[2]);expect(otherWire.material).not.toBe(original[3]);
    expect(source.parent!.getObjectByName("exact-selected-"+component.kind)).toBeDefined();
    display.setExactSelectionV2(view);
    expect([source.material,sourceWire.material,otherSurface.material,otherWire.material]).toEqual(original);
  }
  display.dispose();
});
