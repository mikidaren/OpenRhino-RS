import {expect,it,vi} from "vitest";
import type {KernelSessionCheckpoint} from "../api/kernelSession";
import {DocumentStore} from "./documentStore";
import {prepareKernelSessionDownload} from "./kernelSessionProjectHost";
import {decodeKernelSessionProject} from "../core/kernelSessionProject";
import sample from "../core/kernelSessionProjectWitness.json";

const witness=sample as unknown as KernelSessionCheckpoint,noData=()=>null;
it("cold Store replacement publishes adopted Rust revision with its new scene before notification, once",()=>{
  const store=new DocumentStore<null>(),old=store.bindKernelReadProjection("blank")!;
  expect(old.accept({protocolVersion:1,documentId:"blank",revision:0,ok:true,bodies:[]},undefined)).toBe(true);
  const prior=store.session,token={};
  const reply={protocolVersion:1,documentId:"saved",revision:6,ok:true,bodies:[]} as const;
  const heard=vi.fn(()=>[store.session,store.getKernelReadProjection(),store.getSnapshot().modelUnits]);
  store.subscribe(heard);
  expect(store.replaceWithColdKernel({modelUnits:"cm",exactRegistry:null,sceneMeshes:[],sceneCurves:[]},noData,noData,reply,token,()=>false)).toBe(false);
  expect(heard).not.toHaveBeenCalled();expect(store.session).toBe(prior);expect(old.current()).toBe(true);
  expect(store.replaceWithColdKernel({modelUnits:"cm",exactRegistry:null,sceneMeshes:[],sceneCurves:[]},noData,noData,reply,token,()=>true)).toBe(true);
  expect(heard.mock.results[0]?.value).toEqual([store.session,{documentId:"saved",revision:6,caches:[]},"cm"]);
  expect(heard).toHaveBeenCalledOnce();expect(old.current()).toBe(false);expect(store.hasHistory).toBe(false);
  expect(store.bindKernelReadProjection("saved",{})).toBeUndefined();
  expect(store.bindKernelReadProjection("saved",token)?.current()).toBe(true);
  expect(store.bindKernelReadProjection("saved",token)).toBeUndefined();
});
it("download checkpoint fails on changed metadata or unsupported mixed objects",async()=>{
  let name="Initial",ack!:(r:KernelSessionCheckpoint)=>void;
  const read=()=>({name,meshes:[],curves:[]});
  const pending=prepareKernelSessionDownload(()=>new Promise(r=>{ack=r;}),read,()=>true);
  name="Changed";ack(witness);
  await expect(pending).rejects.toThrow("metadata changed");
  await expect(prepareKernelSessionDownload(async()=>witness,()=>({...read(),groups:[{name:"unsupported",ids:[]}]}),()=>true))
    .rejects.toThrow("Unsupported Rust session project metadata: groups");
  const ready=await prepareKernelSessionDownload(async()=>witness,read,()=>true);
  expect(decodeKernelSessionProject(ready.text)).toMatchObject({kind:"session",archive:{projectMetadata:{name:"Changed"},kernelCheckpoint:{revision:3}}});
  expect(ready.current()).toBe(true);name="After checkpoint";expect(ready.current()).toBe(false);
});
