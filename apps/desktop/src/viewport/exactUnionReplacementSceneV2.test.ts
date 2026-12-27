import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import type {ExactUnionPreviewLeaseV2} from "../app/exactAuthoringV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {mountExactUnionReplacementV2} from "./exactUnionReplacementSceneV2";
const origin={x:0,y:0,z:0},x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
const body=(bodyId:string):KernelRenderCacheV2=>({bodyId,placement:{origin,x_axis,y_axis,normal},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]});
const lease:ExactUnionPreviewLeaseV2={documentId:"proof",revision:2,owner:"union",generation:3,unionOperands:["a","b","c"],
  outputs:[{id:"a",kind:"body"}]};
const committed:KernelReadProjectionV2={documentId:lease.documentId,revision:lease.revision,caches:["a","b","c","sentinel"].map(body),
  unavailable:[],undoDepth:1,redoDepth:0};
const projection:KernelReadProjectionV2={...committed,caches:[body("a")]};
function fixture(samples=true,source=committed){
  const scene=new THREE.Scene(),display=new KernelReadDisplay(),rendered=vi.fn(),invalidate=vi.fn(),retired=vi.fn();
  scene.add(display.group);display.sync(undefined,source);
  const visible=(view=source)=>view.caches.map(c=>display.isExactVisibleV2(view,c.bodyId));
  const mount=(p=projection,l=lease)=>mountExactUnionReplacementV2(scene,display,source,{lease:l,projection:p,rendered,retired},invalidate);
  let contextLost=false;
  const camera=new THREE.PerspectiveCamera(),canvas={isConnected:true,width:200,height:100,ownerDocument:{visibilityState:"visible"},getBoundingClientRect:()=>({x:0,y:0,width:200,height:100}),addEventListener:vi.fn(),removeEventListener:vi.fn()};
  let query:unknown=null;
  const gl={flush:vi.fn(),isContextLost:()=>contextLost,createQuery:()=>({}),deleteQuery:vi.fn(),getQuery:()=>query,beginQuery:(_t:number,q:unknown)=>{query=q;},endQuery:()=>{query=null;},
    ANY_SAMPLES_PASSED:1,CURRENT_QUERY:2,QUERY_RESULT_AVAILABLE:3,QUERY_RESULT:4,getQueryParameter:(_q:unknown,param:number)=>param===3||samples};
  const renderer=(offscreen=false,lost=false)=>({getRenderTarget:()=>offscreen?{}:null,domElement:canvas,
    getContext:()=>lost?{...gl,isContextLost:()=>true}:gl} as unknown as THREE.WebGLRenderer);
  function draw(offscreen=false,lost=false,index=0){
    const mesh=scene.children.filter(c=>c!==display.group).flatMap(c=>c.children).filter(o=>o instanceof THREE.Mesh)[index] as THREE.Mesh|undefined;
    if(!mesh)throw Error("replacement mesh missing");
    const r=renderer(offscreen,lost);
    mesh.onBeforeRender(r,scene,camera,mesh.geometry,mesh.material as THREE.Material,null!);
    mesh.onAfterRender(r,scene,camera,mesh.geometry,mesh.material as THREE.Material,null!);
    return mesh;
  }
  return {scene,display,rendered,invalidate,retired,mount,visible,draw,camera,gl,renderer,loseContext:()=>{contextLost=true;}};
}
describe("union replacement painter",()=>{
  it("hides all originals, waits for a genuine onscreen draw, and restores the same residents on cancellation",async()=>{
    const f=fixture(),roots=[...f.display.group.children];
    const dispose=f.mount();expect(dispose).toBeTypeOf("function");
    expect(f.visible()).toEqual([false,false,false,true]);
    f.draw(true);f.draw(false,true);await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
    const mesh=f.draw();await Promise.resolve();
    expect(f.rendered).toHaveBeenCalledWith(["a"],["a","b","c"],projection,expect.any(Function));
    const current=f.rendered.mock.calls[0][3];expect(current()).toBe(true);
    const hits:THREE.Intersection[]=[];mesh.raycast(new THREE.Raycaster(),hits);expect(hits).toHaveLength(0);
    dispose?.();expect(current()).toBe(false);expect(f.visible()).toEqual([true,true,true,true]);
    expect(f.display.group.children).toEqual(roots);expect(f.scene.children).toEqual([f.display.group]);
  });
  it.each(["clip","selection","revision","mode"] as const)("retires and restores original masks on %s invalidation, dropping queued ACK",async reason=>{
    const f=fixture();f.mount();f.draw();let next=committed;
    switch(reason){
      case "clip": f.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),1)]); break;
      case "selection": f.display.setExactSelectionV2(committed);break;
      case "revision": next={...committed,revision:3};f.display.sync(undefined,next);break;
      case "mode": f.display.setMode("wireframe");break;
    }
    await Promise.resolve();
    expect(f.rendered).not.toHaveBeenCalled();expect(f.retired).toHaveBeenCalledTimes(1);
    expect(f.scene.children).toEqual([f.display.group]);expect(f.visible(next)).toEqual([true,true,true,true]);
  });
  it("refuses a partial or conflicting replacement without masking any committed resident",()=>{
    const f=fixture();
    expect(f.mount({...projection,caches:[]})).toBeUndefined();
    expect(f.mount({...projection,caches:[body("other")]})).toBeUndefined();
    expect(f.mount(projection,{...lease,unionOperands:["a","b","missing"]})).toBeUndefined();
    expect(f.visible()).toEqual([true,true,true,true]);expect(f.scene.children).toEqual([f.display.group]);
  });
  it("does not acknowledge a depth-occluded survivor even after draw submission",async()=>{
    const f=fixture(false),dispose=f.mount();f.draw();await Promise.resolve();
    expect(f.rendered).not.toHaveBeenCalled();expect(f.gl.deleteQuery).toHaveBeenCalledOnce();dispose?.();
  });
  it("revokes a live receipt after moving the pane camera before the next frame",async()=>{
    const f=fixture(),dispose=f.mount();f.draw();await Promise.resolve();
    const proof=f.rendered.mock.calls[0][3];f.camera.position.x+=10;expect(proof()).toBe(false);dispose?.();
  });
  it("refuses wireframe/transparent presentation without hiding or writing any committed source",async()=>{
    for(const mode of ["wireframe","xray","ghosted"] as const){
      const f=fixture();f.display.setMode(mode);expect(f.mount()).toBeUndefined();await Promise.resolve();
      expect(f.visible()).toEqual([true,true,true,true]);expect(f.rendered).not.toHaveBeenCalled();expect(f.retired).toHaveBeenCalledOnce();
    }
  });
  it("restores originals after no verifiable draw within the bounded deadline",()=>{
    vi.useFakeTimers();
    try{const f=fixture();f.mount();vi.advanceTimersByTime(8001);expect(f.rendered).not.toHaveBeenCalled();
      expect(f.retired).toHaveBeenCalledOnce();expect(f.visible()).toEqual([true,true,true,true]);}
    finally{vi.useRealTimers();}
  });
  it("revokes a painted receipt when WebGL context is lost",async()=>{
    const f=fixture(),dispose=f.mount();f.draw();await Promise.resolve();
    const current=f.rendered.mock.calls[0][3];expect(current()).toBe(true);
    f.loseContext();expect(current()).toBe(false);
    dispose?.();expect(f.visible()).toEqual([true,true,true,true]);
  });
  it("rejects another mask issued before or during the union replacement",()=>{
    const f=fixture(),pending=f.display.maskV2(committed,"sentinel")!;
    const dispose=f.mount();pending.hide();
    expect(f.display.maskV2(committed,"sentinel")).toBeUndefined();
    expect(f.visible()).toEqual([false,false,false,true]);
    dispose?.();expect(f.visible()).toEqual([true,true,true,true]);
  });
  it("does not disturb another preview's existing body mask",()=>{
    const f=fixture(),old=f.display.maskV2(committed,"b")!;old.hide();
    expect(f.mount()).toBeUndefined();expect(f.visible()).toEqual([true,false,true,true]);
    old.restore();expect(f.visible()).toEqual([true,true,true,true]);
  });
});

describe("native multi-Boolean replacement painter",()=>{
  const projected=(ids:string[]):KernelReadProjectionV2=>({...projection,caches:ids.map(body)});
  const token=(ids:string[],mask:string[]):ExactUnionPreviewLeaseV2=>({...lease,
    outputs:ids.map(id=>({kind:"body",id})),maskedIds:mask});
  it("paints each resulting body before acknowledging, leaving an unmodified cutter visible",async()=>{
    const f=fixture(),view=projected(["b","split-piece"]),l=token(["b","split-piece"],["b"]);
    const dispose=f.mount(view,l);expect(f.visible()).toEqual([true,false,true,true]);
    f.draw();await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
    f.draw(true,false,1);await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
    f.draw(false,false,1);await Promise.resolve();
    expect(f.rendered).toHaveBeenCalledOnce();
    expect(f.rendered).toHaveBeenCalledWith(["b","split-piece"],["b"],view,expect.any(Function));
    dispose?.();expect(f.visible()).toEqual([true,true,true,true]);
  });
  it.each(["cancel","revision","selection","mode"] as const)("keeps the retained cutting solid as live translucent context and restores its original material on %s",async reason=>{
    const f=fixture(),cutter=f.display.renderSurface("c")!,sentinel=f.display.renderSurface("sentinel")!;
    const original=cutter.material,originalOrder=cutter.renderOrder;
    const untouched=sentinel.material,geometry=cutter.geometry;
    const wire=cutter.parent!.children.find(obj=>obj instanceof THREE.LineSegments) as THREE.LineSegments;
    const wireOriginal=wire.material;
    // Simulate a body carrying per-face authored materials, including a shared material.
    cutter.material=[original as THREE.Material,untouched as THREE.Material];
    const sourceMaterials=cutter.material;
    const view=projected(["a","inside","outside"]),l=token(["a","inside","outside"],["a"]);
    const dispose=f.mount(view,{...l,unionOperands:["a","c"]});
    expect(f.visible()).toEqual([false,true,true,true]);
    expect(f.display.renderSurface("c")).toBe(cutter);
    expect(cutter.geometry).toBe(geometry);
    expect(cutter.material).not.toBe(sourceMaterials);
    const context=cutter.material as THREE.Material[],wireContext=wire.material as THREE.Material;
    expect(context).toHaveLength(2);
    expect(context.every((m,i)=>m!==sourceMaterials[i]&&m.transparent&&m.opacity>0&&m.opacity<1&&!m.depthWrite)).toBe(true);
    expect(wireContext).not.toBe(wireOriginal);expect(wireContext.depthWrite).toBe(false);
    expect(sentinel.material).toBe(untouched);expect((untouched as THREE.Material).depthWrite).toBe(true);
    const materialDispose=vi.fn();context[0].addEventListener("dispose",materialDispose);
    f.draw(false,false,0);f.draw(false,false,1);await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
    f.draw(false,false,2);await Promise.resolve();expect(f.rendered).toHaveBeenCalledOnce();
    const proof=f.rendered.mock.calls[0][3];expect(proof()).toBe(true);
    let next=committed;
    if(reason==="cancel")dispose?.();
    if(reason==="revision"){next={...committed,revision:3};f.display.sync(undefined,next);}
    if(reason==="selection")f.display.setExactSelectionV2(committed);
    if(reason==="mode")f.display.setMode("wireframe");
    expect(proof()).toBe(false);
    expect(cutter.material).toBe(sourceMaterials);
    expect(cutter.renderOrder).toBe(originalOrder);expect(wire.material).toBe(wireOriginal);
    expect(materialDispose).toHaveBeenCalledOnce();
    expect(f.visible(next)).toEqual([true,true,true,true]);
    dispose?.();
  });
  it("proves an empty native result after an actual onscreen masked frame",async()=>{
    const f=fixture(),view=projected([]),l=token([],["a","b"]),previous=vi.fn();
    f.scene.onAfterRender=previous;
    const frame=(offscreen=false,lost=false)=>f.scene.onAfterRender(f.renderer(offscreen,lost),f.scene,f.camera,null!,null!,null!);
    const dispose=f.mount(view,l);expect(f.visible()).toEqual([false,false,true,true]);
    expect(f.scene.children).toEqual([f.display.group]);
    frame(true);frame(false,true);await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
    frame();await Promise.resolve();expect(previous).toHaveBeenCalledTimes(3);
    expect(f.rendered).toHaveBeenCalledOnce();expect(f.rendered).toHaveBeenCalledWith([],["a","b"],view,expect.any(Function));
    const proof=f.rendered.mock.calls[0][3];expect(proof()).toBe(true);
    f.display.clip([]);expect(proof()).toBe(true);
    f.camera.position.x=2;expect(proof()).toBe(false);
    dispose?.();expect(f.visible()).toEqual([true,true,true,true]);expect(f.scene.onAfterRender).toBe(previous);
  });
  it("supports native ready graph and wireframe/section visibility without clearing unrelated solids",async()=>{
    const documented:KernelReadProjectionV2={...committed,documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,
      sourceOmissions:[],layers:[],materials:[],groups:[],definitions:[],objects:[],instances:[],definitionViews:[]}};
    const f=fixture(true,documented);
    f.display.setMode("wireframe");const planes=[new THREE.Plane(new THREE.Vector3(0,0,1),0)];
    f.display.clip(planes);
    const view=projected(["a"]),dispose=f.mount(view,token(["a"],["a","b"]));
    expect(f.visible()).toEqual([false,false,true,true]);
    const mesh=f.draw();expect((mesh.material as THREE.Material).clippingPlanes).toBe(planes);
    await Promise.resolve();expect(f.rendered).toHaveBeenCalledOnce();
    f.display.clip([]);expect(f.retired).toHaveBeenCalledOnce();expect(f.visible()).toEqual([true,true,true,true]);
    dispose?.();
  });
});


it("masks actual selected edge highlights alongside both native roots, verifies both replacement draws and restores the same overlays",async()=>{
  const f=fixture(),binding=bindKernelViewportV2(committed,()=>lease);
  const pickA=binding.resolve(committed.caches[0],"edge",0)!,pickB=binding.resolve(committed.caches[1],"edge",0)!;
  const rootA=f.display.renderSurface("a")!.parent!,rootB=f.display.renderSurface("b")!.parent!;
  const oldA=new Set(rootA.children),oldB=new Set(rootB.children);
  f.display.setExactSelectionV2(committed,undefined,undefined,"subObject",[pickA,pickB]);
  const a=rootA.children.find(x=>!oldA.has(x))!,b=rootB.children.find(x=>!oldB.has(x))!;
  expect(a.visible).toBe(true);expect(b.visible).toBe(true);
  const preview={...committed,caches:[body("a"),body("b")]};
  const token:ExactUnionPreviewLeaseV2={...lease,edgeFeature:true,unionOperands:["a","b"],maskedIds:["a","b"],outputs:[{id:"a",kind:"body"},{id:"b",kind:"body"}]};
  const dispose=f.mount(preview,token)!;expect(dispose).toBeTypeOf("function");
  expect(f.visible()).toEqual([false,false,true,true]);expect(a.visible).toBe(false);expect(b.visible).toBe(false);
  f.draw(false,false,0);await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
  f.draw(false,false,1);await Promise.resolve();
  expect(f.rendered).toHaveBeenCalledTimes(1);expect(f.rendered.mock.calls[0][3]()).toBe(true);
  dispose();expect(a.visible).toBe(true);expect(b.visible).toBe(true);expect(f.visible()).toEqual([true,true,true,true]);f.display.dispose();
});

it("re-samples a fresh camera pose when an unavailable pending GPU query becomes stale during damping, without authorizing the old draw",async()=>{
  const f=fixture(),dispose=f.mount();
  let available=false;
  f.gl.getQueryParameter=(_q,param)=>param===f.gl.QUERY_RESULT_AVAILABLE?available:true;
  f.draw();f.camera.position.x+=.1;f.camera.updateMatrixWorld();await Promise.resolve();
  expect(f.rendered).not.toHaveBeenCalled();expect(f.retired).not.toHaveBeenCalled();expect(f.visible()).toEqual([false,false,false,true]);
  expect(f.gl.deleteQuery).toHaveBeenCalledOnce();
  available=true;f.draw();await Promise.resolve();
  expect(f.rendered).toHaveBeenCalledOnce();const proof=f.rendered.mock.calls[0][3];expect(proof()).toBe(true);
  f.camera.position.x+=.1;expect(proof()).toBe(false);dispose?.();
  expect(f.visible()).toEqual([true,true,true,true]);
});

it("both native output queries must pass at the same physical pose; binary64 orbit recomputation cannot starve the GPU results",async()=>{
  const f=fixture(),view={...projection,caches:[body("a"),body("b")]};
  const token={...lease,maskedIds:["a","b"],unionOperands:["a","b"],outputs:[{id:"a",kind:"body" as const},{id:"b",kind:"body" as const}]};
  const dispose=f.mount(view,token);
  f.camera.position.set(20,14,31);f.camera.updateMatrixWorld();
  f.draw(false,false,0);
  f.camera.position.x+=7.105427357601002e-15;f.camera.quaternion.x+=Number.EPSILON;f.camera.updateMatrixWorld();
  await Promise.resolve();expect(f.rendered).not.toHaveBeenCalled();
  f.draw(false,false,1);await Promise.resolve();expect(f.rendered).toHaveBeenCalledOnce();
  const proof=f.rendered.mock.calls[0][3];expect(proof()).toBe(true);
  f.camera.position.x+=2e-9;f.camera.updateMatrixWorld();expect(proof()).toBe(false);
  dispose?.();expect(f.visible()).toEqual([true,true,true,true]);
});
