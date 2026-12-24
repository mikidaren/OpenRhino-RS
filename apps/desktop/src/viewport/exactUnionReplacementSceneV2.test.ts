import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import type {ExactUnionPreviewLeaseV2} from "../app/exactAuthoringV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {KernelReadDisplay} from "./kernelReadDisplay";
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
function fixture(samples=true){
  const scene=new THREE.Scene(),display=new KernelReadDisplay(),rendered=vi.fn(),invalidate=vi.fn(),retired=vi.fn();
  scene.add(display.group);display.sync(undefined,committed);
  const visible=(view=committed)=>view.caches.map(c=>display.isExactVisibleV2(view,c.bodyId));
  const mount=(p=projection,l=lease)=>mountExactUnionReplacementV2(scene,display,committed,{lease:l,projection:p,rendered,retired},invalidate);
  let contextLost=false;
  const camera=new THREE.PerspectiveCamera(),canvas={isConnected:true,width:200,height:100,ownerDocument:{visibilityState:"visible"},getBoundingClientRect:()=>({x:0,y:0,width:200,height:100}),addEventListener:vi.fn(),removeEventListener:vi.fn()};
  let query:unknown=null;
  const gl={flush:vi.fn(),isContextLost:()=>contextLost,createQuery:()=>({}),deleteQuery:vi.fn(),getQuery:()=>query,beginQuery:(_t:number,q:unknown)=>{query=q;},endQuery:()=>{query=null;},
    ANY_SAMPLES_PASSED:1,CURRENT_QUERY:2,QUERY_RESULT_AVAILABLE:3,QUERY_RESULT:4,getQueryParameter:(_q:unknown,param:number)=>param===3||samples};
  function draw(offscreen=false,lost=false){
    const mesh=scene.children.filter(c=>c!==display.group).flatMap(c=>c.children).find(o=>o instanceof THREE.Mesh) as THREE.Mesh|undefined;
    if(!mesh)throw Error("replacement mesh missing");
    const renderer={getRenderTarget:()=>offscreen?{}:null,domElement:canvas,getContext:()=>lost?{...gl,isContextLost:()=>true}:gl} as unknown as THREE.WebGLRenderer;
    mesh.onBeforeRender(renderer,scene,camera,mesh.geometry,mesh.material as THREE.Material,null!);
    mesh.onAfterRender(renderer,scene,camera,mesh.geometry,mesh.material as THREE.Material,null!);
    return mesh;
  }
  return {scene,display,rendered,invalidate,retired,mount,visible,draw,camera,gl,loseContext:()=>{contextLost=true;}};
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
