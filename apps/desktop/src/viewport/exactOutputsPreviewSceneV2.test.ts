import * as THREE from "three";
import {describe,expect,it,vi} from "vitest";
import type {ExactPreviewOutputsLeaseV2} from "../app/exactAuthoringV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {mountExactOutputsPreviewV2} from "./exactOutputsPreviewSceneV2";

const origin={x:0,y:0,z:0},x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
const placement={origin,x_axis,y_axis,normal};
const lease:ExactPreviewOutputsLeaseV2={documentId:"proof",revision:2,owner:"array",generation:3,
  outputs:[{id:"body",kind:"body"},{id:"curve",kind:"curve"}]};
const committed:KernelReadProjectionV2={documentId:lease.documentId,revision:lease.revision,caches:[],
  unavailable:[],undoDepth:1,redoDepth:0};
const projection:KernelReadProjectionV2={...committed,caches:[{bodyId:"body",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}],
  curveCaches:[{entityId:"curve",representation:"line",positions:[[0,0,0],[0,1,0]],placement}]};
const tick=()=>Promise.resolve();
function setup(){
  const scene=new THREE.Scene(),camera=new THREE.PerspectiveCamera(),rendered=vi.fn(),invalidate=vi.fn();
  const render=(object:THREE.Mesh|THREE.Line|THREE.Points,offscreen=false,lost=false)=>object.onAfterRender(
    {getRenderTarget:()=>offscreen?{}:null,getContext:()=>({isContextLost:()=>lost})} as THREE.WebGLRenderer,
    scene,camera,object.geometry,object.material as THREE.Material,null!);
  const nodes=()=>{
    let body:THREE.Mesh|undefined,curve:THREE.Line|undefined;
    scene.traverse(o=>{
      if(o instanceof THREE.Mesh)body=o;
      if(o instanceof THREE.Line&&o.geometry.attributes.position.count===2&&o.parent?.parent===scene)curve=o;
    });
    if(!body||!curve)throw Error("expected body surface and standalone curve");
    return {body,curve};
  };
  const mount=(p=projection,view=committed,draft=lease)=>mountExactOutputsPreviewV2(scene,view,{lease:draft,projection:p,rendered},invalidate);
  return {scene,nodes,mount,render,rendered,invalidate};
}
describe("detached exact output painter",()=>{
  it("only acknowledges after every resident has drawn to the onscreen viewport, once",async()=>{
    const f=setup(),dispose=f.mount(),{body,curve}=f.nodes();
    f.render(body);f.render(curve,true);f.render(curve,false,true);await tick();
    expect(f.rendered).not.toHaveBeenCalled();
    f.render(curve);await tick();
    expect(f.rendered).toHaveBeenCalledWith(["body","curve"],projection);
    f.render(body);f.render(curve);await tick();
    expect(f.rendered).toHaveBeenCalledTimes(1);
    dispose?.();expect(f.scene.children).toHaveLength(0);
  });
  it("waits for a detached native point to paint after the body and curve",async()=>{
    const f=setup(),point={entityId:"point",point:{x:11,y:12,z:13}};
    const staged={...projection,pointCaches:[point]};
    const draft:ExactPreviewOutputsLeaseV2={...lease,outputs:[...lease.outputs,{id:"point",kind:"point"}]};
    const dispose=f.mount(staged,committed,draft);
    expect(dispose).toBeTypeOf("function");
    const {body,curve}=f.nodes();
    let pointNode:THREE.Points|undefined;
    f.scene.traverse(o=>{if(o instanceof THREE.Points)pointNode=o;});
    expect(pointNode?.position.toArray()).toEqual([11,12,13]);
    f.render(body);f.render(curve);await tick();
    expect(f.rendered).not.toHaveBeenCalled();
    f.render(pointNode!,true);await tick();
    expect(f.rendered).not.toHaveBeenCalled();
    f.render(pointNode!);await tick();
    expect(f.rendered).toHaveBeenCalledTimes(1);
    expect(f.rendered).toHaveBeenCalledWith(["body","curve","point"],staged);
    dispose?.();expect(f.scene.children).toHaveLength(0);
    expect(f.mount(staged,{...committed,pointCaches:[point]},draft)).toBeUndefined();
  });
  it("does not release queued paint acknowledgements after an overlay is unmounted",async()=>{
    const f=setup(),dispose=f.mount(),{body,curve}=f.nodes();
    f.render(body);f.render(curve);dispose?.();await tick();
    expect(f.rendered).not.toHaveBeenCalled();
    expect(f.scene.children).toHaveLength(0);
  });
  it("refuses a partial, stale or conflicting output projection before mounting anything",()=>{
    const f=setup();
    expect(f.mount({...projection,curveCaches:[]})).toBeUndefined();
    expect(f.mount(projection,{...committed,revision:3})).toBeUndefined();
    expect(f.mount(projection,{...committed,caches:projection.caches})).toBeUndefined();
    expect(f.scene.children).toHaveLength(0);
    expect(f.invalidate).not.toHaveBeenCalled();
  });
});
