import {expect,it,vi} from "vitest";
import {canonicalPart} from "./rhino/prismPilot";
import {ExactDocumentRegistry} from "./rhino/exactDocument";
import type {CanonicalReply} from "../api/canonicalKernel";
import {DocumentStore} from "./documentStore";
import type {KernelReadReply} from "./kernelReadProjection";
import witness from "./rhino/sketchRectangleExactPullWitness.json";

const quiet=()=>null;
function reply(revision:number):KernelReadReply {
  const w=structuredClone(witness),e=w.body.edges[0]!;
  return {protocolVersion:1,ok:true,documentId:"rust-doc",revision,bodies:[{
    body:w.body,
    display:{...w.localMesh,edges:[[0,0,0],[1,0,0]],triangleFaceIds:w.triangleFaceIds,edgeSegmentIds:[e.id],
      volume:w.localTopology.volume},
  }]} as unknown as KernelReadReply;
}
it("publishes only validated readonly Rust-derived buffers and confirms ordinal picks against the exact presented cache",()=>{
  const store=new DocumentStore<null>(),binding=store.bindKernelReadProjection("rust-doc")!,input=reply(0);
  const listener=vi.fn(),off=store.subscribe(listener);
  expect(binding.accept(input,undefined)).toBe(true);
  const frame=store.getKernelReadProjection()!,cache=frame.caches[0]!,w=input.bodies[0]!;
  const {x,y,z}=w.body.placement.origin,p=w.display.positions[0]!;
  expect(cache.positions[0]).toEqual([p[0]+x,p[1]+y,p[2]+z]);
  expect(Object.isFrozen(cache.positions[0])).toBe(true);
  expect(Object.isFrozen(cache.normals[0])).toBe(true);
  expect(Object.isFrozen(cache.indices)).toBe(true);
  expect(()=>{(cache.positions[0] as unknown as number[])[0]=777;}).toThrow();
  (w.display.positions[0] as unknown as number[])[0]=777;
  expect(cache.positions[0]?.[0]).not.toBe(777);
  expect(store.pickKernelDisplay(cache,"face",0)).toMatchObject({id:w.display.triangleFaceIds[0],revision:0});
  expect(store.pickKernelDisplay(cache,"edge",0)).toMatchObject({id:w.display.edgeSegmentIds[0],revision:0});
  expect(store.pickKernelDisplay({...cache},"face",0)).toBeUndefined();
  expect(store.pickKernelDisplay(cache,"edge",1)).toBeUndefined();
  expect(store.pickKernelDisplay(cache,"face",.5)).toBeUndefined();
  expect(store.getSnapshot().sceneMeshes).toEqual([]); expect(store.hasHistory).toBe(false);expect(listener).toHaveBeenCalledOnce();
  off();
});
it("refuses out-of-order results, wrong document, malformed pick map, and old cache after a valid newer Rust revision",()=>{
  const store=new DocumentStore<null>(),binding=store.bindKernelReadProjection("rust-doc")!;
  expect(binding.accept(reply(1),undefined)).toBe(true);
  const prev=store.getKernelReadProjection()!,cache=prev.caches[0]!;
  expect(binding.accept(reply(2),0)).toBe(false);
  expect(binding.accept(reply(1),1)).toBe(false);
  expect(binding.accept({...reply(2),documentId:"another-doc"},1)).toBe(false);
  const w=reply(2), b=w.bodies[0]!;
  expect(binding.accept({...w,bodies:[{...b,display:{...b.display,edgeSegmentIds:["wrong-edge"]}}]},1)).toBe(false);
  expect(store.getKernelReadProjection()).toBe(prev);
  expect(binding.accept(reply(2),1)).toBe(true);
  expect(store.pickKernelDisplay(cache,"face",0)).toBeUndefined();
  expect(store.getKernelReadProjection()?.revision).toBe(2);
  expect(store.commit({sceneMeshes:[],sceneCurves:[],exactRegistry:null},quiet,quiet,"replace")).toBe(false);
  expect(binding.current()).toBe(true);
  expect(store.getKernelReadProjection()?.revision).toBe(2);
  binding.dispose();expect(binding.current()).toBe(false);expect(binding.accept(reply(3),2)).toBe(false);
});
it("generic Store cannot mutate or shadow a Rust-owned ID; normal SKP/DXF-style ordinary commits remain independent",()=>{
  const store=new DocumentStore<null>(),binding=store.bindKernelReadProjection("rust-doc")!;
  expect(binding.accept(reply(0),undefined)).toBe(true);
  const frame=store.getKernelReadProjection()!,id=frame.caches[0]!.shellId,publish=vi.fn();
  const mesh={...structuredClone(witness.localMesh),id} as typeof witness.localMesh & {id:string};
  const before=store.getSnapshot(),{revision,marker}=store;
  expect(store.commit({sceneMeshes:[mesh as never]},quiet,publish)).toBe(false);
  expect(store.updateLegacy({sceneMeshes:[mesh as never]},quiet)).toBe(false);
  expect(store.commit({deletedMeshIds:[id]},quiet,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();expect(store.getSnapshot()).toBe(before);
  expect(store.getKernelReadProjection()).toBe(frame);expect(store.revision).toBe(revision);expect(store.marker).toBe(marker);
  const ordinary={...mesh,id:"ordinary-import"};
  expect(store.commit({sceneMeshes:[ordinary as never]},quiet,publish)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[0]).toBe(ordinary);
  expect(store.getKernelReadProjection()).toBe(frame);
});


it("opens no legacy exact route during startup or after transport disposal",()=>{
  const store=new DocumentStore<null>(),boot=store.bindKernelReadProjection("rust-doc")!;
  const legacy=canonicalPart(witness as unknown as Extract<CanonicalReply,{ok:true}>,"Default");
  const exactRegistry=ExactDocumentRegistry.from([legacy.owner]);
  expect(store.commit({exactRegistry,sceneMeshes:[legacy.mesh]},quiet,quiet)).toBe(false);
  expect(store.bindKernelReadProjection("another-worker")).toBeUndefined();
  boot.dispose();expect(boot.accept(reply(0),undefined)).toBe(false);
  const binding=store.bindKernelReadProjection("rust-doc")!;
  expect(binding.accept(reply(0),undefined)).toBe(true);
  const cache=store.getKernelReadProjection()!.caches[0]!;
  binding.dispose();
  expect(binding.current()).toBe(false);
  expect(binding.accept(reply(1),0)).toBe(false);
  expect(store.pickKernelDisplay(cache,"face",0)).toBeUndefined();
  expect(store.bindKernelReadProjection("another-worker")).toBeUndefined();
  expect(store.commit({sceneMeshes:[legacy.mesh]},quiet,quiet)).toBe(false);
});


it("keeps a visible Rust body and its face ID unchanged when a distinct ordinary import is refused",()=>{
  const store=new DocumentStore<null>(),binding=store.bindKernelReadProjection("rust-doc")!;
  expect(binding.accept(reply(1),undefined)).toBe(true);
  const frame=store.getKernelReadProjection()!,cache=frame.caches[0]!;
  const ordinary={...structuredClone(witness.localMesh),id:"unrelated-obj"};
  const publish=vi.fn();
  expect(store.commit({sceneMeshes:[ordinary as never]},quiet,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getKernelReadProjection()).toBe(frame);
  expect(store.pickKernelDisplay(cache,"face",0)).toMatchObject({id:cache.triangleFaceIds[0],revision:1});
  binding.dispose();
  expect(store.bindKernelReadProjection("another-worker")).toBeUndefined();
});
