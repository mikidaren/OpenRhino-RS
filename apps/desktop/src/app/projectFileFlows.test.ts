import {expect,it,vi} from "vitest";
import type {ChangeEvent} from "react";
import {serializeTomo3DProjectStrict,type Tomo3DProjectFile} from "../core/projectIO";
import {DocumentStore} from "./documentStore";
import {createOpenGate} from "./projectOpen";
import {createProjectIngress} from "./projectIngress";
import {createProjectReplace,createProjectSave} from "./projectPersistence";

const model={name:"A",meshes:[],curves:[],blueprint:{version:"1",name:"A",description:"",nodes:[],wires:[]}};
const text=serializeTomo3DProjectStrict(model);
const payload={kind:"legacy" as const,project:JSON.parse(text) as Tomo3DProjectFile};
const deferred=<T,>()=>{let resolve!:(value:T)=>void; const promise=new Promise<T>(r=>resolve=r);return {promise,resolve};};
const picker=(file:File)=>({target:{files:[file],value:file.name}} as unknown as ChangeEvent<HTMLInputElement>);
const file=(name:string,value:string)=>Object.assign(new Blob([value]),{name,lastModified:0}) as File;

function fixture() {
  const store=new DocumentStore<unknown>();
  const graph={};
  const begin=createOpenGate(()=>({session:store.session,revision:store.revision,graph}));
  const log=vi.fn(),status=vi.fn();
  const storeRead=()=>model;
  return {store,begin,log,status,storeRead};
}

it("picker Open A cannot publish after newer invalid shared JSON intent B",async()=>{
  const f=fixture(),old=deferred<string>(),readOld=vi.fn(()=>old.promise);
  const apply=vi.fn(async()=>true), cad=vi.fn();
  const ingress=createProjectIngress({
    beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:apply,log:f.log,setStatus:f.status,tomo3dmLabel:"private",
    captureNativeRhino:()=>()=>true,importNativeRhino:vi.fn(),importStep:vi.fn(),
    importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:cad,
  });
  const oldFile=file("old.tomo3d.json",text);
  oldFile.text=readOld;
  const oldEvent=picker(oldFile), running=ingress.onOpenProjectFile(oldEvent);
  expect(oldEvent.target.value).toBe("");
  await ingress.onImportFile(picker(file("new.tomo3d.json","{")));
  old.resolve(text);
  await running;
  expect(apply).not.toHaveBeenCalled();
  expect(cad).not.toHaveBeenCalled();
  expect(f.log).toHaveBeenCalledTimes(1);
  expect(f.log.mock.calls[0][1]).toMatch(/^Open:/);
});

it("recognized native Rhino import never retries the ordinary importer when exact refuses",async()=>{
  const f=fixture(), exact=vi.fn(async()=>false), cad=vi.fn();
  const ingress=createProjectIngress({
    beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:vi.fn(),log:f.log,setStatus:f.status,tomo3dmLabel:"private",
    captureNativeRhino:()=>()=>true,importNativeRhino:exact,importStep:vi.fn(),
    importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:cad,
  });
  const input=file("native.3dm","3D Geometry File Format       70abcdefghijkl");
  await ingress.onImportDroppedFiles([input],1);
  expect(exact).toHaveBeenCalledOnce();
  expect(cad).not.toHaveBeenCalled();
  expect(f.log).not.toHaveBeenCalled();
});

it("ordinary replacement keeps cancellation inert and publishes only in original order",async()=>{
  const f=fixture(),order:string[]=[];
  let confirm=false;
  const replace=createProjectReplace({
    store:f.store,log:f.log,setStatus:f.status,lang:"en",currentProjectName:()=>"A",readCurrentSaveProject:f.storeRead,
    legacyKernel:()=>null,interactive:()=>false,rustProjectLocked:()=>false,refuseRustReplacement:()=>false,
    hasProjectWork:()=>true,blankLayoutSheet:undefined,confirm:()=>confirm,
    resetBeforeLegacyPublish:()=>{order.push("before");},
    publish:()=>{order.push("publish");return true;},adoptV2:vi.fn(),setPendingCold:vi.fn(),
    afterPublish:async()=>{order.push("after");return {ready:true,visibilityOnOpen:null};},
  });
  expect(await replace(f.begin(),payload,"open.tomo3d.json")).toBe(false);
  expect(order).toEqual([]);
  confirm=true;
  expect(await replace(f.begin(),payload,"open.tomo3d.json")).toBe(true);
  expect(order).toEqual(["before","publish","after"]);
});

it("a successful but superseded V2 checkpoint cannot publish a browser download or rename the next document",async()=>{
  const f=fixture(), receipt=deferred<string>(),entered=deferred<boolean>(),download=vi.fn(),didDownload=vi.fn();
  let session:object=f.store.session;
  const store={get session(){return session;},revision:f.store.revision,getSnapshot:()=>f.store.getSnapshot(),
    getKernelReadProjection:()=>f.store.getKernelReadProjection()};
  const save=createProjectSave({
    store,log:f.log,readCurrentSaveProject:f.storeRead,refuseSaveDuringExplicitEdit:()=>false,getName:()=>"before",
    didDownload,activeV2:()=>true,checkpointV2:()=>{entered.resolve(true);return receipt.promise;},rustProjectLocked:()=>true,
    legacyKernel:()=>null,interactive:()=>false,chinese:()=>false,download,
  });
  const running=save("before");
  await entered.promise;
  session={};
  receipt.resolve(text);
  expect(await running).toBe(false);
  expect(download).not.toHaveBeenCalled();
  expect(didDownload).not.toHaveBeenCalled();
});
