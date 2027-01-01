import {describe,expect,it,vi} from "vitest";
import type {ChangeEvent} from "react";
import {serializeTomo3DProjectStrict,type Tomo3DProjectFile} from "../core/projectIO";
import {DocumentStore} from "./documentStore";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
import {createOpenGate,readOpenFile} from "./projectOpen";
import {createProjectIngress} from "./projectIngress";
import {pack,type ProjectAssets} from "../tomoAsset/archive";
import {MAX_KERNEL_PROJECT_BYTES,MAX_LEGACY_PROJECT_BYTES} from "./projectSizeProbe";
import {importExactNative3dmV2} from "./exactNative3dmImportV2";
import {createProjectReplace,createProjectSave} from "./projectPersistence";

const model={name:"A",meshes:[],curves:[],blueprint:{version:"1",name:"A",description:"",nodes:[],wires:[]}};
const text=serializeTomo3DProjectStrict(model);
const payload={kind:"legacy" as const,project:JSON.parse(text) as Tomo3DProjectFile};
const deferred=<T,>()=>{let resolve!:(value:T)=>void,reject!:(error:Error)=>void; const promise=new Promise<T>((r,j)=>{resolve=r;reject=j;});return {promise,resolve,reject};};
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

it.each([
  [0,"Import: the selected .3dm file is empty."],
  [39,"Exact Rhino .3dm: the selected file is too short to import (minimum 40 bytes)."],
  [32*1024*1024+1,"Exact Rhino .3dm: the selected file exceeds the 32 MiB import limit."],
] as const)("routes a %i-byte Rhino picker refusal without reading the whole file",async(size,message)=>{
  const f=fixture(),active=vi.fn(),owner={active} as unknown as Parameters<typeof importExactNative3dmV2>[0];
  const exact=vi.fn((x:File,current:()=>boolean)=>importExactNative3dmV2(owner,x,()=>true,current,f.log));
  const ingress=createProjectIngress({
    beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:vi.fn(),log:f.log,setStatus:f.status,tomo3dmLabel:"private",
    captureNativeRhino:()=>()=>true,importNativeRhino:exact,importStep:vi.fn(),
    importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:vi.fn(),
  });
  const prefix=file("case.3dm","3D Geometry File Format       80abcdefgh").slice(0,Math.min(40,size));
  const slice=vi.fn(()=>prefix),arrayBuffer=vi.fn();
  await ingress.onImportFile(picker({name:"case.3dm",size,slice,arrayBuffer} as unknown as File));
  expect(f.log.mock.calls).toEqual([["error",message]]);
  expect(slice).toHaveBeenCalledTimes(size===0?0:1);
  if(size!==0)expect(slice).toHaveBeenCalledWith(0,40);
  expect(exact).toHaveBeenCalledTimes(size===0?0:1);expect(arrayBuffer).not.toHaveBeenCalled();
  expect(active).not.toHaveBeenCalled();
});

it.each(["other","TOMO"] as const)("keeps %s bytes on their ordinary non-exact .3dm route",async(kind)=>{
  const f=fixture(),exact=vi.fn();
  const ingress=createProjectIngress({
    beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:vi.fn(),log:f.log,setStatus:f.status,tomo3dmLabel:"private",
    captureNativeRhino:()=>()=>true,importNativeRhino:exact,importStep:vi.fn(),
    importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:vi.fn(),
  });
  const prefix=new Uint8Array(40);
  if(kind==="TOMO"){
    prefix.set(new TextEncoder().encode("3D Geometry File Format       60"));
    new DataView(prefix.buffer).setUint32(32,6,true);
  }
  const arrayBuffer=vi.fn().mockRejectedValue(new Error("stop after checking legacy routing"));
  await ingress.onImportFile(picker({name:"case.3dm",size:32*1024*1024+1,
    slice:()=>new Blob([prefix]),arrayBuffer} as unknown as File));
  expect(exact).not.toHaveBeenCalled();expect(arrayBuffer).toHaveBeenCalledOnce();
});

// Actual 312-byte ordinary GUI Export3DM from the 8de39f3 production release,
// one 7200 m legacy line (SHA-256 1a288155ed40d04763d45e7afd9bd2afd6dfd4cefce9447810dbdf47eda66033).
const guiTomoBytes=()=>Uint8Array.from(atob("M0QgR2VvbWV0cnkgRmlsZSBGb3JtYXQgICAgICAgNjA8AAAABgAAAE1FVEHJAAAAeyJmb3JtYXQiOiJPcGVuTlVSQlMgdjYiLCJnZW5lcmF0b3IiOiJUT01PM0QiLCJ2ZXJzaW9uIjo2MCwibWVzaENvdW50IjowLCJjdXJ2ZUNvdW50IjoxLCJib3VuZHMyZCI6eyJtaW5YIjowLCJtaW5ZIjowLCJtYXhYIjo3MjAwLCJtYXhZIjowfSwibGF5ZXJzIjpbeyJuYW1lIjoiMCIsImNvbG9yIjpbMjMwLDIzNCwyNDBdfV0sIm1lc2hQcm9wcyI6W119Q1VSVi8AAAANAGNhZC1jcnYtMDAwMDEBADACAAAAAAAAAAAAAAAAAAAAAAAA4UUAAAAAAAAAAEVORCAAAAAA"),c=>c.charCodeAt(0));
it.each(["actual","truncated_meta","wrong_generator","bad_end","native_comment"] as const)(
  "routes %s independently of the Rhino v6 banner alone",async(kind)=>{
    const f=fixture(),exact=vi.fn(),cad=vi.fn();let b=guiTomoBytes();
    if(kind==="truncated_meta")b=b.slice(0,57);
    if(kind==="wrong_generator")b[86]^=1; // change the producer marker
    if(kind==="bad_end")b[b.length-1]=1;
    if(kind==="native_comment")new DataView(b.buffer).setUint32(32,1,true);
    const ingress=createProjectIngress({
      beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:vi.fn(),log:f.log,setStatus:f.status,tomo3dmLabel:"private",
      captureNativeRhino:()=>()=>true,importNativeRhino:exact,importStep:vi.fn(),
      importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:cad,
    });
    await ingress.onImportFile(picker(new File([b],"case.3dm")));
    if(kind==="actual"){
      expect(exact).not.toHaveBeenCalled();expect(cad).toHaveBeenCalledOnce();
      const result=cad.mock.calls[0][0];expect(result.meshes).toHaveLength(0);expect(result.curves).toHaveLength(1);
      expect(result.curves[0].points).toEqual([{x:0,y:0,z:0},{x:7200,y:0,z:0}]);
    }else{expect(exact).toHaveBeenCalledOnce();expect(cad).not.toHaveBeenCalled();}
  }
);

it.each(["picker","drop"] as const)("abandons late TOMO bytes and errors after New/Open intent (%s)",async(route)=>{
  // A newer Open/New can reserve the real gate without changing the visible
  // document yet. A fake incremented revision would miss this window.
  for(const completes of [true,false]){
    const f=fixture(),arrival=vi.fn(),exact=vi.fn(),start=deferred<void>(),finish=deferred<ArrayBuffer>();
    const capture=vi.fn(()=>()=>true);
    const ingress=createProjectIngress({
      beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:vi.fn(),log:f.log,setStatus:f.status,tomo3dmLabel:"private",
      captureNativeRhino:capture,importNativeRhino:exact,importStep:vi.fn(),
      importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:arrival,
    });
    const bytes=guiTomoBytes(),picked=new File([bytes],"self.3dm");
    vi.spyOn(picked,"arrayBuffer").mockImplementation(()=>{start.resolve();return finish.promise;});
    const old=route==="picker"?ingress.onImportFile(picker(picked)):ingress.onImportDroppedFiles([picked],1);
    await start.promise;f.begin(); // same reservation used by App's New/Open
    if(completes)finish.resolve(bytes.buffer);else finish.reject(new Error("late file read"));
    await old;
    expect(capture).toHaveBeenCalledOnce();expect(arrival).not.toHaveBeenCalled();
    expect(exact).not.toHaveBeenCalled();expect(f.log).not.toHaveBeenCalled();
  }
});

it("does not import the private exchange into an already protected Rust document",async()=>{
  const f=fixture(),arrival=vi.fn(),exact=vi.fn(),anchor={};
  const gate=createOpenGate(()=>({session:anchor,revision:0,graph:anchor,rustLocked:true}));
  const ingress=createProjectIngress({
    beginOpen:gate,beginDocumentIntent:gate,applyTomo3DProject:vi.fn(),log:f.log,setStatus:f.status,tomo3dmLabel:"private",
    captureNativeRhino:()=>()=>true,importNativeRhino:exact,importStep:vi.fn(),
    importGrasshopperFile:vi.fn(),importReferenceImage:vi.fn(),openCadFile:vi.fn(),openSkpFile:vi.fn(),handleImportedGeometry:arrival,
  });
  const picked=new File([guiTomoBytes()],"self.3dm"),read=vi.spyOn(picked,"arrayBuffer");
  await ingress.onImportFile(picker(picked));expect(read).not.toHaveBeenCalled();
  expect(arrival).not.toHaveBeenCalled();expect(exact).not.toHaveBeenCalled();
  expect(f.log.mock.calls).toEqual([["error","Import: TOMO exchange geometry requires a writable legacy scene."]]);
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

it("publishes a parsed standalone graph as editable with an explicitly deferred preview",async()=>{
  const f=fixture(),ticket=f.begin();
  const opened=await readOpenFile(ticket,file("Assembly.orbp",JSON.stringify(model.blueprint)));
  expect(opened.kind).toBe("project");
  if(opened.kind!=="project")return;
  const order:string[]=[];
  const afterPublish=vi.fn(async()=>{order.push("preview choice");return {ready:true,visibilityOnOpen:null,previewDeferred:true};});
  const replace=createProjectReplace({
    store:f.store,log:f.log,setStatus:f.status,lang:"en",currentProjectName:()=>"A",readCurrentSaveProject:f.storeRead,
    legacyKernel:()=>null,interactive:()=>false,rustProjectLocked:()=>false,refuseRustReplacement:()=>false,
    hasProjectWork:()=>false,blankLayoutSheet:undefined,confirm:()=>true,
    resetBeforeLegacyPublish:()=>{order.push("reset");},
    publish:()=>{order.push("graph published");return true;},adoptV2:vi.fn(),setPendingCold:vi.fn(),afterPublish,
  });
  expect(await replace(ticket,opened.payload,"Assembly.orbp")).toBe(true);
  expect(order).toEqual(["reset","graph published","preview choice"]);
  expect(afterPublish).toHaveBeenCalledWith(expect.anything(),expect.objectContaining({standaloneBlueprint:true}));
  expect(f.log).toHaveBeenCalledWith("result",expect.stringContaining("Preview not evaluated; use Compile."));
  expect(f.status).toHaveBeenCalledWith(expect.stringContaining("Preview not evaluated; use Compile."));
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
    const f=fixture(), apply=vi.fn(async()=>true), geometry=vi.fn(),restore=vi.fn<(assets?:ProjectAssets)=>void>();
    return {...f,apply,geometry,restore,ingress:createProjectIngress({
      restoreAssets:restore,beginOpen:f.begin,beginDocumentIntent:f.begin,applyTomo3DProject:apply,log:f.log,setStatus:f.status,tomo3dmLabel:"private",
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
      expect(f.apply).toHaveBeenCalledWith(expect.anything(),{kind:"legacy",project:JSON.parse(text)},input.name,false,{kind:"session",archive:JSON.parse(raw)});
      expect(f.geometry).not.toHaveBeenCalled();
    });
  }
  it.each(["open","import","drop"] as const)("old CLI raw V2 .tomo3d is accepted through exact native ingress only: %s",async route=>{
    const f=ports(),raw=archive(2),input=file("old-cli.tomo3d",raw);
    if(route==="drop")await f.ingress.onImportDroppedFiles([input],1);
    else await f.ingress[route==="open"?"onOpenProjectFile":"onImportFile"](picker(input));
    expect(f.apply).toHaveBeenCalledWith(expect.anything(),{kind:"legacy",project:JSON.parse(text)},input.name,false,{kind:"session",archive:JSON.parse(raw)});
    expect(f.geometry).not.toHaveBeenCalled();expect(f.log).not.toHaveBeenCalled();
  });
  it.each([text, "{}", "{", archive(3), "TSA1invalid"])("reserved .tomo3d never falls through to legacy or geometry on invalid package %s",async raw=>{
    const f=ports();await f.ingress.onImportFile(picker(file("invalid.tomo3d",raw)));
    expect(f.apply).not.toHaveBeenCalled();expect(f.geometry).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/^Open:/));
  });
  it("invalid texture checksum keeps both the previous native and asset authorities",async()=>{
    const f=ports(),raw=archive(2),hash="a".repeat(64);
    const input=Object.assign(pack(raw,[],new Map(),[{hash,name:"damaged",file:new Blob(["wrong bytes"],{type:"image/png"})}]),{name:"bad.tomo3d",lastModified:0}) as File;
    await f.ingress.onOpenProjectFile(picker(input));
    expect(f.apply).not.toHaveBeenCalled();expect(f.restore).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringContaining("checksum mismatch"));
  });
  it("old CLI project above the previous legacy JSON limit uses its native decoder",async()=>{
    const f=ports(),raw=archive(2),input=file("large.tomo3d",raw);
    Object.defineProperty(input,"size",{value:MAX_LEGACY_PROJECT_BYTES+1});
    await f.ingress.onOpenProjectFile(picker(input));expect(f.apply).toHaveBeenCalledOnce();expect(f.geometry).not.toHaveBeenCalled();
  });
  it("refuses oversized misnamed raw V2 before reading the complete text",async()=>{
    const f=ports(),input=file("large.tomo3d",archive(2)),read=vi.spyOn(input,"text");
    Object.defineProperty(input,"size",{value:MAX_KERNEL_PROJECT_BYTES+1});
    await f.ingress.onOpenProjectFile(picker(input));expect(read).not.toHaveBeenCalled();expect(f.apply).not.toHaveBeenCalled();
  });
  it("TSA1 retains texture resource bytes and hash through the native open route",async()=>{
    const f=ports(),raw=archive(2),texture=new Blob([new Uint8Array([137,80,78,71,13,10,26,10])],{type:"image/png"});
    const payload=new Uint8Array(await texture.arrayBuffer());
    const hash=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",payload)),n=>n.toString(16).padStart(2,"0")).join("");
    const input=Object.assign(pack(raw,[],new Map(),[{hash,name:"texture.png",file:texture}]),{name:"native.tomo3d",lastModified:0}) as File;
    await f.ingress.onOpenProjectFile(picker(input));
    expect(f.apply).toHaveBeenCalledWith(expect.anything(),{kind:"legacy",project:JSON.parse(text)},"native.tomo3d.json",false,{kind:"session",archive:JSON.parse(raw)},undefined,expect.any(Function));
    expect(f.restore).not.toHaveBeenCalled(); // only successful native installation owns package assets
    const installAssets=(f.apply.mock.calls[0] as unknown[])[6] as ()=>void;installAssets();
    const restored=f.restore.mock.calls[0]?.[0]?.textures?.[0];
    expect(restored?.hash).toBe(hash);expect(new Uint8Array(await restored!.file.arrayBuffer())).toEqual(payload);
    expect(f.geometry).not.toHaveBeenCalled();
  });
  it.each([3,4])("native-only version %i never falls through to ordinary import",async version=>{
    const f=ports(),input=file("review.tomo",archive(version));
    await f.ingress.onImportFile(picker(input));
    expect(f.apply).not.toHaveBeenCalled();expect(f.geometry).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/Open:.*archive/i));
  });
  it("rejects oversized .tomo without reading it into renderer memory",async()=>{
    const f=ports(),input=file("oversize.tomo",""),read=vi.fn();
    Object.defineProperties(input,{size:{value:MAX_KERNEL_PROJECT_BYTES+1},text:{value:read}});
    await f.ingress.onOpenProjectFile(picker(input));
    expect(read).not.toHaveBeenCalled();expect(f.apply).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/256 MiB/));
  });
  it.each(["survey.tomo3d.json","survey.openrhino.json","survey.blueprint.json","renamed.json"])(
    "refuses an oversized V2 %s before reading the whole file, even with the schema after a large field",async name=>{
      const f=ports(),input=file(name,JSON.stringify({note:"x".repeat(81000),...JSON.parse(archive(2))}));
      Object.defineProperty(input,"size",{value:MAX_KERNEL_PROJECT_BYTES+1});
      const read=vi.spyOn(input,"text");
      await f.ingress.onImportFile(picker(input));
      expect(read).not.toHaveBeenCalled();expect(f.apply).not.toHaveBeenCalled();expect(f.geometry).not.toHaveBeenCalled();
      expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/256 MiB/));
    });
  it.each(["tower.tomo","tower.tomo3d.json"])("routes a /2 archive above the former portable limit through the Rust host: %s",async name=>{
    const f=ports(),raw=archive(2),input=file(name,raw);
    // Model the picker size independently from the small codec-framing payload.
    // Native benchmarks exercise actual large archive bytes.
    Object.defineProperty(input,"size",{value:MAX_LEGACY_PROJECT_BYTES+1});
    const read=vi.spyOn(input,"text");
    await f.ingress.onOpenProjectFile(picker(input));
    expect(read).toHaveBeenCalledOnce();
    expect(f.apply).toHaveBeenCalledWith(expect.anything(),{kind:"legacy",project:JSON.parse(text)},name,false,{kind:"session",archive:JSON.parse(raw)});
    expect(f.geometry).not.toHaveBeenCalled();
  });
  it("retains the separate legacy limit for reserved .tomo files",async()=>{
    const f=ports(),input=file("legacy.tomo",text),read=vi.spyOn(input,"text");
    Object.defineProperty(input,"size",{value:MAX_LEGACY_PROJECT_BYTES+1});
    await f.ingress.onOpenProjectFile(picker(input));
    expect(read).not.toHaveBeenCalled();expect(f.apply).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("error",expect.stringMatching(/64 MiB/));
  });
  it("keeps large ordinary projects valid even with a V2 marker in the nested description",async()=>{
    const f=ports(),input=file("legacy.tomo3d.json",JSON.stringify({description:{schemaVersion:"tomo3d.project.kernel-session/2"},...JSON.parse(text)}));
    Object.defineProperty(input,"size",{value:MAX_LEGACY_PROJECT_BYTES+1});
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
