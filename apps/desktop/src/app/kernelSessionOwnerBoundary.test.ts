import {expect,it,vi} from "vitest";
import type {KernelSessionCheckpoint,KernelSessionReply} from "../api/kernelSession";
import type {TriMeshData} from "../types/blueprint";
import sample from "../core/kernelSessionProjectWitness.json";
import meshWitness from "./rhino/sketchRectangleExactPullWitness.json";
import {decodeKernelSessionProject} from "../core/kernelSessionProject";
import {startDefaultKernelRead,type DefaultKernelCommand} from "./defaultKernelRead";
import {DocumentStore} from "./documentStore";
import {prepareKernelSessionDownload} from "./kernelSessionProjectHost";

const nil=()=>null;
const ordinary={...meshWitness.localMesh,id:"ordinary-obj"} as unknown as TriMeshData;
const witness=sample as unknown as KernelSessionCheckpoint;
const box={op:"createBox",shellId:"managed",dims:[2,3,4]} as const;
const ack=(documentId:string,revision:number)=>({ok:true,protocolVersion:1,documentId,revision,bodies:[]} as const);

it("holds out an ordinary import before the first Rust Apply ACK and while only Rust history remains",async()=>{
  const store=new DocumentStore<null>(), publish=vi.fn();
  let api:DefaultKernelCommand|null=null, finish!:(reply:KernelSessionReply)=>void;
  const stop=startDefaultKernelRead(store,vi.fn(),id=>({
    dispose:()=>{},retire:async()=>{},request:cmd=>cmd.op==="open"?Promise.resolve(ack(id,0)):
      new Promise<KernelSessionReply>(resolve=>{finish=resolve;}),
  }),value=>{api=value;})!;
  await Promise.resolve();
  const owner=api! as DefaultKernelCommand, initial=store.getKernelReadProjection()!;
  const startRevision=store.revision,startMarker=store.marker, live=store.getSnapshot();
  const run=owner.run({...box,dims:[2,3,4]});
  expect(store.commit({sceneMeshes:[ordinary]},nil,publish)).toBe(false);
  expect(store.commit({modelUnits:"cm"},nil,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(live);
  expect(store.getKernelReadProjection()).toBe(initial);
  finish(ack(initial.documentId,1));
  await expect(run).resolves.toBe(true);
  const after=store.getKernelReadProjection()!;
  expect(after.caches).toEqual([]);
  expect(store.commit({sceneMeshes:[ordinary]},nil,publish)).toBe(false);
  expect(store.updateLegacy({sceneMeshes:[ordinary]},nil)).toBe(false);
  store.checkpoint(nil);
  expect(store.undo(nil,publish)).toBe(false);
  expect(store.redo(nil,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.revision).toBe(startRevision);
  expect(store.marker).toBe(startMarker);
  expect(store.hasHistory).toBe(false);
  expect(store.getKernelReadProjection()).toBe(after);
  stop();
});

it("keeps a Rust checkpoint savable while letting safe host metadata change without a second Undo stack",async()=>{
  const store=new DocumentStore<null>(), binding=store.bindKernelReadProjection(witness.documentId)!;
  expect(binding.accept(ack(witness.documentId,witness.revision),undefined)).toBe(true);
  const before=store.getKernelReadProjection()!;
  const read=()=>({name:"Exact",meshes:store.getSnapshot().sceneMeshes,curves:store.getSnapshot().sceneCurves});
  const save=async()=>decodeKernelSessionProject((await prepareKernelSessionDownload(async()=>witness,read,()=>true)).text);
  const base=await save();
  const publish=vi.fn();
  expect(store.commit({sceneMeshes:[ordinary]},nil,publish)).toBe(false);
  expect(store.commit({groups:[{name:"legacy",ids:[ordinary.id]}]},nil,publish)).toBe(false);
  expect(store.commit({selectedMeshIds:[],selectedCurveIds:[]},nil,publish)).toBe(true);
  expect(store.commit({modelUnits:"cm"},nil,publish)).toBe(true);
  expect(store.getSnapshot().modelUnits).toBe("cm");
  expect(publish).toHaveBeenCalledTimes(2);
  expect(store.hasHistory).toBe(false);
  expect(store.getKernelReadProjection()).toBe(before);
  expect(await save()).toMatchObject({kind:"session",archive:{kernelCheckpoint:witness}});
  expect(base).toMatchObject({kind:"session",archive:{kernelCheckpoint:witness}});
});

it("keeps ordinary imports journalled when only the default blank Rust bootstrap exists",()=>{
  const store=new DocumentStore<null>(),binding=store.bindKernelReadProjection("ordinary-doc")!;
  expect(binding.accept(ack("ordinary-doc",0),undefined)).toBe(true);
  const publish=vi.fn();
  expect(store.commit({sceneMeshes:[ordinary]},nil,publish)).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual([ordinary]);
  expect(store.hasHistory).toBe(true);
  expect(store.undo(nil,publish)).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
});


it("releases the mutation hold for an explicit initial rejection but not for a lost ACK",async()=>{
  for(const lost of [false,true]) {
    const store=new DocumentStore<null>();
    let api:DefaultKernelCommand|null=null;
    const stop=startDefaultKernelRead(store,vi.fn(),id=>({
      dispose:()=>{},retire:async()=>{},
      request:cmd=>cmd.op==="open"?Promise.resolve(ack(id,0)):
        lost?Promise.reject(Error("missing ACK")):Promise.resolve({
          ok:false,protocolVersion:1,documentId:id,revision:0,
          error:{code:"invalidRequest",message:"refused"},
        }),
    }),value=>{api=value;})!;
    await Promise.resolve();
    const owner=api! as DefaultKernelCommand;
    await expect(owner.run({...box,dims:[2,3,4]})).resolves.toBe(false);
    expect(store.commit({sceneMeshes:[ordinary]},nil,nil)).toBe(!lost);
    expect(store.hasHistory).toBe(!lost);
    if(lost) {
      stop();
      expect(store.bindKernelReadProjection("another-worker")).toBeUndefined();
      expect(store.commit({sceneMeshes:[ordinary]},nil,nil)).toBe(false);
    } else stop();
  }
});
