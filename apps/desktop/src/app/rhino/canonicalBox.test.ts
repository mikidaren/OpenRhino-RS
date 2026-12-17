import {expect,it,vi} from "vitest";
import type {CanonicalBody,CanonicalReply,CanonicalRequest} from "../../api/canonicalKernel";
import {makeBox} from "../../core/geometry/meshBuilders";
import {deserializeTomo3DProject,serializeTomo3DProject,serializeTomo3DProjectStrict} from "../../core/projectIO";
import type {CurveData} from "../../types/blueprint";
import {DocumentStore} from "../documentStore";
import {createOpenGate,readOpenFile} from "../projectOpen";
import type {DocSnapshot} from "../types";
import {createCanonicalBoxService,type CanonicalBoxInput} from "./canonicalBox";
import {restoreCanonicalDocument} from "./exactDocument";
import {canonicalPart,pickedFaceId,restoreExact} from "./prismPilot";

vi.mock("../../api/canonicalKernel",()=>({isCanonicalArchiveReadEnabled:()=>false,isCanonicalKernelEnabled:()=>false,runCanonical:vi.fn()}));

const box:CanonicalBoxInput={dims:[4,3,2],placement:{
  origin:{x:12,y:15,z:-1},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
}};
const peers=()=>({
  sceneMeshes:[{...JSON.parse(JSON.stringify(makeBox(1,1,1,{x:3,y:4,z:0}))),id:"imported"}],
  sceneCurves:[{id:"loose-line",kind:"Line",closed:false,points:[{x:2,y:1,z:0},{x:7,y:1,z:0}]} as CurveData],
});

// Transport stub only. Native/WASM geometry is exercised independently; the
// owner gate, transaction history, project writer and hydration here are real.
function result(req:Extract<CanonicalRequest,{op:"createBox"}>):Extract<CanonicalReply,{ok:true}> {
  const id=req.shellId,top=id+"/face/z+";
  const localMesh={...makeBox(4,3,2,{x:0,y:0,z:1}),id};
  const body:CanonicalBody={format:"tomo.brep/1",placement:req.placement!,
    shell:{id,topFace:top,faces:[top]},vertices:[],edges:[],coedges:[],loops:[],faces:[]};
  return {ok:true,protocolVersion:1,unit:"m",body,localMesh,
    localTopology:{shellId:id,volume:24,topFaceId:top,faces:[]},
    triangleFaceIds:localMesh.indices.map(()=>top).slice(0,localMesh.indices.length/3)};
}

function fixture() {
  const store=new DocumentStore<null>();
  const ordinary=peers();
  const capture=()=>null,publish=()=>{};
  const commit=(patch:Partial<DocSnapshot>)=>store.commit(patch,capture,publish);
  commit(ordinary);
  const active={layer:"Default",writable:true,relations:{} as object};
  const read=()=>({session:store.session,revision:store.revision,scene:store.getSnapshot(),...active});
  const solve=vi.fn(async(req:Extract<CanonicalRequest,{op:"createBox"}>):Promise<CanonicalReply>=>result(req));
  const prepare=createCanonicalBoxService({read,commit},solve);
  const save=()=>{
    const {sceneMeshes:meshes,sceneCurves:curves,exactRegistry}=store.getSnapshot();
    return serializeTomo3DProjectStrict({meshes,curves,...exactRegistry?.projectBodies()});
  };
  return {store,ordinary,capture,publish,commit,active,read,solve,prepare,save};
}

it("adds a picked Rust owner and cache with one confirm, leaves ordinary geometry and can reopen",async()=>{
  const {store,ordinary,capture,publish,prepare,save}=fixture();
  const before=store.getSnapshot();
  const preview=await prepare(box);
  expect(store.getSnapshot()).toBe(before);
  preview.mesh.positions[0]![2]=12345; // never borrow a viewport preview buffer
  expect(preview.confirm()).toBe(true);
  expect(preview.confirm()).toBe(false);
  expect(store.revision).toBe(2);
  const after=store.getSnapshot();
  const owner=after.exactRegistry!.get(preview.mesh.id)!;
  expect(after.exactRegistry?.scope).toBe("mixed");
  expect(after.sceneMeshes[0]).toBe(ordinary.sceneMeshes[0]);
  expect(after.sceneCurves[0]).toBe(ordinary.sceneCurves[0]);
  expect(after.sceneMeshes[1]?.positions[0]?.[2]).not.toBe(12345);
  const face={kind:"face" as const,meshId:owner.shellId,triangleIndices:[0],vertexIndices:[0,1,2],
    normal:[0,0,1] as [number,number,number],centroid:[12,15,1] as [number,number,number],area:12};
  expect(pickedFaceId(owner,face)).toBe(owner.shellId+"/face/z+");
  expect(pickedFaceId(owner,{...face,meshId:"imported"})).toBeUndefined();

  const json=save();
  expect(JSON.parse(json)).toMatchObject({schemaVersion:9,canonicalDisplayIds:[owner.shellId],
    meshes:[{id:"imported"},{id:owner.shellId,canonicalDisplayOwner:owner.shellId}]});
  // A persisted display is not the authority. It is replaced in place by the Rust read.
  const file=JSON.parse(json);
  file.meshes[1].positions[0][2]=54321;
  const parsed=deserializeTomo3DProject(JSON.stringify(file));
  if(!parsed.ok) throw Error(parsed.error);
  const read=vi.fn(async(archive,layer)=>canonicalPart(result({
    op:"createBox",protocolVersion:1,unit:"m",dims:box.dims,placement:box.placement,shellId:archive.body.shell.id,
  }),layer));
  expect(()=>restoreExact(parsed.project,()=>true)).toThrow(/Enable the canonical/);
  const restored=await restoreCanonicalDocument(parsed.project,read,()=>true);
  expect(read).toHaveBeenCalledTimes(1);
  expect(restored.meshes[0]).toBe(parsed.project.meshes[0]);
  expect(restored.meshes[1]?.positions).toEqual(after.sceneMeshes[1]?.positions);
  const reopened=new DocumentStore<null>();
  expect(reopened.commit({sceneMeshes:restored.meshes,sceneCurves:parsed.project.curves,exactRegistry:restored.registry},
    capture,publish,"replace")).toBe(true);
  expect(reopened.getSnapshot().sceneCurves[0]?.id).toBe("loose-line");

  expect(store.undo(capture,publish)).toBe(true);
  expect(store.getSnapshot().exactRegistry).toBeNull();
  expect(store.getSnapshot().sceneMeshes).toEqual(ordinary.sceneMeshes);
  expect(store.redo(capture,publish)).toBe(true);
  expect(store.getSnapshot().exactRegistry?.get(owner.shellId)).toBe(owner);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(after.sceneMeshes[1]);
});

it("revokes old or canceled previews across entry points, protects layers and rejects unsupported scope",async()=>{
  const {store,active,read,commit,solve,prepare}=fixture();
  const first=await prepare(box);
  const second=await prepare(box); // other entry point uses the same service
  first.cancel();
  expect(first.confirm()).toBe(false);
  active.writable=false;
  expect(second.confirm()).toBe(false);
  active.writable=true;
  const cancelled=await prepare(box);
  cancelled.cancel();
  expect(cancelled.confirm()).toBe(false);
  const old=await prepare(box);
  const ordinary=peers();
  expect(commit({sceneCurves:[...ordinary.sceneCurves,{...ordinary.sceneCurves[0]!,id:"new-line"}]})).toBe(true);
  expect(old.confirm()).toBe(false);
  const pending=await prepare(box);
  active.relations={blocks:[{name:"locked project scope"}]};
  await expect(prepare(box)).rejects.toThrow(/compatible loose objects/);
  active.relations={};
  expect(pending.confirm()).toBe(false);
  expect(solve).toHaveBeenCalledTimes(5);
  const failed=createCanonicalBoxService({read,commit},async()=>({
    ok:false,protocolVersion:1,unit:"m",error:"kernelUnavailable",
  }));
  await expect(failed(box)).rejects.toThrow(/kernelUnavailable/);
  expect(store.revision).toBe(2);
  expect(store.getSnapshot().exactRegistry).toBeNull();
});

it("drops a delayed solve from the replaced document without a checkpoint",async()=>{
  const {store,capture,publish,commit,read}=fixture();
  let finish:()=>void=()=>{};
  const prepare=createCanonicalBoxService({read,commit},request=>new Promise(resolve=>{
    finish=()=>resolve(result(request));
  }));
  const pending=prepare(box);
  expect(store.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},capture,publish,"replace")).toBe(true);
  const replacement=store.getSnapshot();
  finish();
  await expect(pending).rejects.toThrow(/preview expired/);
  expect(store.getSnapshot()).toBe(replacement);
  expect(store.hasHistory).toBe(false);
});

it("rejects partial v9 writes, orphan markers and attempts to read their cache as legacy geometry",async()=>{
  const {prepare,save}=fixture();
  expect((await prepare(box)).confirm()).toBe(true);
  expect((await prepare(box)).confirm()).toBe(true);
  const good=JSON.parse(save());
  for(const edit of [
    (p:typeof good)=>{p.canonicalBodies.pop();p.canonicalDisplayIds.pop();},
    (p:typeof good)=>{delete p.meshes[1].canonicalDisplayOwner;},
    (p:typeof good)=>{p.meshes[0].canonicalDisplayOwner=p.meshes[1].id;},
    (p:typeof good)=>{p.meshes[1].canonicalDisplayOwner=p.meshes[2].id;},
    (p:typeof good)=>{p.canonicalDisplayIds[0]=p.canonicalDisplayIds[1];},
    (p:typeof good)=>{p.meshes[0].id=p.meshes[1].id;},
    (p:typeof good)=>{p.schemaVersion=8;},
    (p:typeof good)=>{p.schemaVersion=5;},
    (p:typeof good)=>{p.schemaVersion=2;delete p.canonicalBodies;delete p.canonicalDisplayIds;},
  ]){
    const file=structuredClone(good);
    edit(file);
    expect(deserializeTomo3DProject(JSON.stringify(file))).toMatchObject({ok:false});
  }
  const raw=JSON.stringify(good);
  expect(deserializeTomo3DProject(raw.replace('"canonicalDisplayOwner":',
    '"canonicalDisplayOwner":"shadow","canonicalDisplayOwner":'))).toMatchObject({ok:false});
  expect(()=>serializeTomo3DProject({meshes:good.meshes})).toThrow(/schema 9/);

  const appLess={schemaVersion:9,canonicalDisplayIds:good.canonicalDisplayIds};
  const ticket=createOpenGate(()=>({session:{},revision:0,graph:{}}))();
  expect(await readOpenFile(ticket,{name:"snapshot.json",text:async()=>JSON.stringify(appLess)},true))
    .toMatchObject({kind:"error"});
});
