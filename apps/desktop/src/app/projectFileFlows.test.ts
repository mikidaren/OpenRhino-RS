import {describe,expect,it,vi} from "vitest";
import type {ChangeEvent} from "react";
import {serializeTomo3DProjectStrict,type Tomo3DProjectFile} from "../core/projectIO";
import {DocumentStore} from "./documentStore";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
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
  expect(f.log).toHaveBeenCalledWith("result",expect.stringContaining(
    `${payload.project.meshes.length} meshes, ${payload.project.curves.length} curves, ${payload.project.blueprint.nodes.length} blueprint nodes.`));
});

it("a successful but superseded V2 checkpoint cannot publish a browser download or rename the next document",async()=>{
  const f=fixture(), receipt=deferred<string>(),entered=deferred<boolean>(),download=vi.fn(),didDownload=vi.fn();
  let session:object=f.store.session;
  const store={get session(){return session;},revision:f.store.revision,getSnapshot:()=>f.store.getSnapshot(),
    getKernelReadProjection:()=>f.store.getKernelReadProjection(),getKernelReadProjectionV2:()=>f.store.getKernelReadProjectionV2()};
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

it("a stale or missing native read cannot print counts from another document; ordinary saves retain their callback",async()=>{
  for(const mode of ["pinned","stale","missing","ordinary"] as const){
    const f=fixture(),didDownload=vi.fn(),download=vi.fn(),lease={documentId:"one",revision:9};
    const read=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{
      op:"read",undoDepth:0,redoDepth:0,views:[
        ...["first","second"].map(entityId=>({entityId,display:{kind:"body",status:"unavailable",code:"noTessellation"}})),
        {entityId:"guide",display:{kind:"curve",status:"unavailable",code:"noTessellation"}},
        {entityId:"sentinel",display:{kind:"point",status:"ready",point:{x:0,y:0,z:0}}},
      ]}},lease)!;
    const view=vi.fn<()=>typeof read|undefined>();
    if(mode==="pinned")view.mockReturnValue(read);
    if(mode==="stale")view.mockReturnValueOnce(read).mockReturnValueOnce({...read,documentId:"another"});
    const store={get session(){return f.store.session;},revision:f.store.revision,getSnapshot:()=>f.store.getSnapshot(),
      getKernelReadProjection:()=>f.store.getKernelReadProjection(),getKernelReadProjectionV2:view};
    const save=createProjectSave({store,didDownload,download,activeV2:()=>mode!=="ordinary",
      checkpointV2:async()=>text,refuseSaveDuringExplicitEdit:()=>false,readCurrentSaveProject:f.storeRead,
      getName:()=>"sample",rustProjectLocked:()=>false,legacyKernel:()=>null,interactive:()=>false,chinese:()=>false,log:f.log});
    expect(await save()).toBe(true);
    if(mode==="ordinary"){
      expect(didDownload).toHaveBeenCalledWith("sample","sample.tomo3d.json");
      expect(view).not.toHaveBeenCalled();
    }else if(mode==="pinned"){
      expect(didDownload).toHaveBeenCalledWith("sample","sample.tomo3d.json",expect.stringContaining("native revision 9: root geometry: 2 bodies, 1 curve, 1 point"));
    }else{
      expect(didDownload).toHaveBeenCalledWith("sample","sample.tomo3d.json","Native inventory unavailable.");
    }
    expect(download).toHaveBeenCalledOnce();
  }
});

describe("desktop project extension routing",()=>{
  const ports=()=>{
    const f=fixture(), apply=vi.fn(async()=>true), geometry=vi.fn();
    return {...f,apply,geometry,ingress:createProjectIngress({
      beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:apply,log:f.log,setStatus:f.status,tomo3dmLabel:"private",
      captureNativeRhino:()=>()=>true,importNativeRhino:vi.fn(),importStep:vi.fn(),
      importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:geometry,
    })};
  };
  const archive=(version:number)=>JSON.stringify({app:"TOMO3D",schemaVersion:`tomo3d.project.kernel-session/${version}`,
    kernelRevision:1,kernelCheckpoint:"opaque-native-checkpoint",projectMetadata:JSON.parse(text)});
  for(const route of ["open","import","drop"] as const){
    it(`${route}: .TOMO exact V2 uses the project host, never geometry`,async()=>{
      const f=ports(),raw=archive(2),input=file("设计.TOMO",raw);
      if(route==="drop")await f.ingress.onImportDroppedFiles([input],1);
      else await f.ingress[route==="open"?"onOpenProjectFile":"onImportFile"](picker(input));
      expect(f.apply).toHaveBeenCalledOnce();
      expect(f.apply).toHaveBeenCalledWith(expect.anything(),{kind:"legacy",project:JSON.parse(text)},input.name,false,raw);
      expect(f.geometry).not.toHaveBeenCalled();
    });
  }
  it.each([3,4])("native-only version %i never falls through to ordinary import",async version=>{
    const f=ports(),input=file("review.tomo",archive(version));
    await f.ingress.onImportFile(picker(input));
    expect(f.apply).not.toHaveBeenCalled();expect(f.geometry).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/Open:.*archive/i));
  });
  it("rejects oversized .tomo without reading it into renderer memory",async()=>{
    const f=ports(),input=file("oversize.tomo",""),read=vi.fn();
    Object.defineProperties(input,{size:{value:64*1024*1024+1},text:{value:read}});
    await f.ingress.onOpenProjectFile(picker(input));
    expect(read).not.toHaveBeenCalled();expect(f.apply).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/64 MiB/));
  });
  it.each(["survey.tomo3d.json","survey.openrhino.json","survey.blueprint.json","renamed.json"])(
    "refuses an oversized V2 %s before reading the whole file, even with the schema after a large field",async name=>{
      const f=ports(),input=file(name,JSON.stringify({note:"x".repeat(81000),...JSON.parse(archive(2))}));
      Object.defineProperty(input,"size",{value:64*1024*1024+1});
      const read=vi.spyOn(input,"text");
      await f.ingress.onImportFile(picker(input));
      expect(read).not.toHaveBeenCalled();expect(f.apply).not.toHaveBeenCalled();expect(f.geometry).not.toHaveBeenCalled();
      expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/64 MiB/));
    });
  it("keeps large ordinary projects valid even with a V2 marker in the nested description",async()=>{
    const f=ports(),input=file("legacy.tomo3d.json",JSON.stringify({description:{schemaVersion:"tomo3d.project.kernel-session/2"},...JSON.parse(text)}));
    Object.defineProperty(input,"size",{value:64*1024*1024+1});
    await f.ingress.onOpenProjectFile(picker(input));
    expect(f.apply).toHaveBeenCalledOnce();
  });
  it("reads ordinary project bytes only once across the two codec probes",async()=>{
    const f=ports(),input=file("plan.tomo",text),read=vi.fn(async()=>text);
    input.text=read;
    await f.ingress.onImportFile(picker(input));
    expect(f.apply).toHaveBeenCalledOnce();expect(read).toHaveBeenCalledOnce();
  });
  it("reserves .tomo and rejects mixed project drops before any document action",async()=>{
    const f=ports(),bad=file("model.tomo","{}");
    await f.ingress.onImportFile(picker(bad));
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/^Open:/));
    const good=file("model.tomo",text);
    await f.ingress.onImportDroppedFiles([good],2);
    expect(f.apply).not.toHaveBeenCalled();
  });
});
