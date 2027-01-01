import {describe,it,expect,vi} from "vitest";
import {createKernelSessionV2Client} from "../api/kernelSessionV2";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {DocumentStore} from "./documentStore";
import {createProjectReplace} from "./projectPersistence";
import {captureMetadata,decodeKernelSessionProjectV2} from "./kernelSessionProjectHostV2";
import {runManagedProjectCommand} from "./managedProjectCommand";
import {createSceneLight,type SceneLight} from "../core/sceneLightModel";

const slot="93824578-2a6a-4caa-8bf5-9077d8fa23aa";
const state=()=>({name:"First floor",meshes:[],curves:[]});
function fixture(){
  const store=new DocumentStore<unknown>(),events:string[]=[];
  let meta=JSON.stringify(captureMetadata(state())),approve=true,current=true,readOk=true,expireAtConfirm=false;
  const docs=new Map<string,number>(); const expireTicket=()=>{current=false;};
  let publishedLights:SceneLight[]=[]; let decision=true, lateDecision=false, saveFailed=false;
  const make=()=>createKernelSessionV2Client({native:true,invokeLibrary:async(op,args)=>{
    if(op==="project_library_stage_v1"){events.push("stage:"+args.documentId);docs.set(args.documentId,7);
      return {projectId:slot,documentId:args.documentId,revision:7,metadataJson:meta};}
    if(!("expectedRevision" in args)||args.expectedRevision!==docs.get(args.documentId))throw Error("stale");
    events.push("save:"+args.documentId);meta=args.metadataJson;
    return {projectId:slot,documentId:args.documentId,revision:args.expectedRevision};
  },invokeNative:async(_,{request})=>{
    const q=JSON.parse(request);events.push(q.op+":"+q.documentId);
    if(q.op==="stage_open") { docs.set(q.documentId,7); return JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision:7,result:{op:q.op}}); }
    if(docs.get(q.documentId)!==q.expectedRevision)throw Error("unknown");
    const result=q.op==="read"?{op:"read",undoDepth:1,redoDepth:0,views:[]}: {op:q.op};
    if(q.op==="close")docs.delete(q.documentId);
    return JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision:q.expectedRevision,
      result:q.op==="read"&&!readOk?{op:"read",views:42}:result});
  }});
  const app=createExactAppSessionV2(store,true,make);
  const replace=createProjectReplace({store,legacyKernel:()=>null,interactive:()=>false,currentProjectName:()=>"old",
    readCurrentSaveProject:state,rustProjectLocked:app.locked,refuseRustReplacement:()=>true,hasProjectWork:app.locked,
    blankLayoutSheet:undefined,confirm:()=>{events.push("confirm");if(expireAtConfirm)current=false;return approve},lang:"en",log:vi.fn(),setStatus:vi.fn(),
    captureExactPrior:()=>{const view=store.getKernelReadProjectionV2();return {view,ready:()=>store.getKernelReadProjectionV2()===view&&(!view||app.active()?.controller.canSave()===true)};},
    approveFileReplacement:async(current:()=>boolean)=>{events.push("decision");if(lateDecision)expireTicket();return decision&&!saveFailed&&current();},
    adoptV2:app.adopt,setPendingCold:vi.fn(),resetBeforeLegacyPublish:()=>events.push("reset"),afterPublish:async()=>{
      events.push("finish");return {ready:true,visibilityOnOpen:null};},publish:(patch,cold)=>{
      if(!cold||!("projection" in cold.opened))throw Error("not exact");
      return store.replaceWithColdKernelV2(patch,()=>({}),()=>{events.push("publish");publishedLights=patch.sceneLights??[];},cold.opened.projection,
        cold.opened,cold.opened.token,cold.current,cold.managedPrior);
    }});
  const open=()=>{
    const view=store.getKernelReadProjectionV2();return replace.fromLibrary({current:()=>current,unchanged:()=>current},slot,view,
      ()=>store.getKernelReadProjectionV2()===view&&(!view||app.active()?.controller.canSave()===true),
      (valid,install)=>app.adopt({managedProject:slot},valid,install));
  };
  const fileOpen=()=>{const decoded=decodeKernelSessionProjectV2(JSON.stringify({app:"TOMO3D",schemaVersion:"tomo3d.project.kernel-session/2",kernelRevision:7,kernelCheckpoint:"{}",projectMetadata:JSON.parse(meta)}));
    if(decoded.kind!=="session")throw Error("invalid fixture");
    return replace({current:()=>current,unchanged:()=>current},{kind:"legacy",project:decoded.archive.projectMetadata},"next.tomo3d",false,decoded,undefined,()=>events.push("assets"));
  };
  return {store,app,docs,events,open,fileOpen,denyFile:()=>{decision=false;},allowFile:()=>{decision=true;},lateFile:()=>{lateDecision=true;},failSave:()=>{saveFailed=true;},lights:()=>publishedLights,setLights:(lights?:SceneLight[])=>{meta=JSON.stringify(captureMetadata({...state(),lights}));},expire:()=>{expireAtConfirm=true;},deny:()=>{approve=false},allow:()=>{approve=true},badMetadata:()=>{meta='{"name":1,"name":2}'},
    badRead:()=>{readOk=false}};
}
describe("managed library: native receipt, staged read, then user discard and store CAS",()=>{
  it("saves a ready revision, keeps the original on cancel, and only retires it after accepted replacement",async()=>{
    const f=fixture();expect(await f.open()).toBe(true);
    const prior=f.store.getKernelReadProjectionV2()!,initialSession=f.store.session;
    expect(prior.revision).toBe(7);expect(await f.app.saveManaged(state)).toBe(slot);
    f.deny();const offset=f.events.length;expect(await f.open()).toBe(false);
    expect(f.store.getKernelReadProjectionV2()).toBe(prior);expect(f.store.session).toBe(initialSession);
    expect([...f.docs.keys()]).toEqual([prior.documentId]);expect(f.events.slice(offset).map(s=>s.split(":")[0])).toEqual(["stage","read","confirm","close"]);
    f.allow();const start=f.events.length;expect(await f.open()).toBe(true);
    expect(f.store.getKernelReadProjectionV2()?.documentId).not.toBe(prior.documentId);
    expect(f.events.slice(start).map(s=>s.split(":")[0])).toEqual(["stage","read","confirm","publish","close","reset","finish"]);
    expect(f.docs.size).toBe(1);expect(f.app.active()?.controller.canSave()).toBe(true);
  });
  it("publishes validated managed lights and clears stale ones only after accepted replacement",async()=>{
    const f=fixture(),light=createSceneLight("Spotlight",{id:"fixture",position:[2,3,4],target:[0,0,0],intensity:7});
    f.setLights([light]);expect(await f.open()).toBe(true);expect(f.lights()).toEqual([light]);
    const prior=f.store.getKernelReadProjectionV2();f.setLights();f.deny();expect(await f.open()).toBe(false);
    expect(f.store.getKernelReadProjectionV2()).toBe(prior);expect(f.lights()).toEqual([light]);
    f.allow();expect(await f.open()).toBe(true);expect(f.lights()).toEqual([]);
  });
  it("does not adopt after the source ticket expires during discard confirmation",async()=>{
    const f=fixture();expect(await f.open()).toBe(true);const prior=f.store.getKernelReadProjectionV2()!;
    f.expire();const start=f.events.length;expect(await f.open()).toBe(false);
    expect(f.events.slice(start).map(s=>s.split(":")[0])).toEqual(["stage","read","confirm","close"]);
    expect(f.store.getKernelReadProjectionV2()).toBe(prior);expect([...f.docs.keys()]).toEqual([prior.documentId]);
  });
  it.each(["badMetadata","badRead"] as const)("invalid %s retires only the acknowledged staging incarnation",async failure=>{
    const f=fixture();expect(await f.open()).toBe(true);const previous=f.store.getKernelReadProjectionV2()!;
    const start=f.events.length;f[failure]();expect(await f.open()).toBe(false);
    expect(f.store.getKernelReadProjectionV2()).toBe(previous);expect([...f.docs.keys()]).toEqual([previous.documentId]);
    expect(f.events.slice(start)).not.toContain("confirm");expect(f.events[f.events.length-1]).toMatch(/^close:/);
  });
  it("web, macros, paths and invalid syntax never invoke a library operation",async()=>{
    const save=vi.fn(),open=vi.fn(),log=vi.fn();for(const [desktop,manual,text] of [
      [false,true,"SaveToLibrary"],[true,false,"SaveToLibrary"],[true,true,"SaveToLibrary yes"],[true,true,"OpenFromLibrary /etc/foo"],
      [true,true,"OpenFromLibrary "+slot+" tail"],
    ] as const)await runManagedProjectCommand(text,{desktop,manual,save,open,log});
    expect(save).not.toHaveBeenCalled();expect(open).not.toHaveBeenCalled();expect(log.mock.calls.every(([k])=>k==="error")).toBe(true);
  });
});

describe("direct exact project replacement reuses managed staged adoption",()=>{
  it("stages a file before decision and atomically installs the exact replacement",async()=>{
    const f=fixture();expect(await f.open()).toBe(true);
    const prior=f.store.getKernelReadProjectionV2()!,session=f.store.session;
    const light=createSceneLight("PointLight",{id:"direct",position:[2,3,4]});
    f.setLights([light]);const n=f.events.length;
    expect(await f.fileOpen()).toBe(true);
    expect(f.events.slice(n).map(s=>s.split(":")[0])).toEqual(["stage_open","read","decision","publish","close","reset","assets","finish"]);
    expect(f.store.getKernelReadProjectionV2()?.documentId).not.toBe(prior.documentId);
    expect(f.store.session).not.toBe(session);expect(f.lights()).toEqual([light]);expect(f.docs.size).toBe(1);
  });
  it.each(["denyFile","lateFile","failSave"] as const)("retains the exact prior on %s",async(refuse)=>{
    const f=fixture(),light=createSceneLight("PointLight",{id:"prior"});
    f.setLights([light]);expect(await f.open()).toBe(true);
    const prior=f.store.getKernelReadProjectionV2()!,session=f.store.session,n=f.events.length;
    f.setLights();f[refuse]();expect(await f.fileOpen()).toBe(false);
    expect(f.events.slice(n).map(s=>s.split(":")[0])).toEqual(["stage_open","read","decision","close"]);
    expect(f.store.getKernelReadProjectionV2()).toBe(prior);expect(f.store.session).toBe(session);
    expect(f.lights()).toEqual([light]);expect([...f.docs.keys()]).toEqual([prior.documentId]);
  });
  it("does not ask to discard a prior project after a malformed native read",async()=>{
    const f=fixture();expect(await f.open()).toBe(true);const prior=f.store.getKernelReadProjectionV2()!,n=f.events.length;f.badRead();
    expect(await f.fileOpen()).toBe(false);expect(f.events.slice(n).map(s=>s.split(":")[0])).toEqual(["stage_open","read","close"]);
    expect(f.store.getKernelReadProjectionV2()).toBe(prior);expect([...f.docs.keys()]).toEqual([prior.documentId]);
  });
});
