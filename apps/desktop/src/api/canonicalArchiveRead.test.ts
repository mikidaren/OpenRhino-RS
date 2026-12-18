import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import {readRetainedDxfAssets} from "../cad/retainedDxfArchive";
import { restoreExact } from "../app/rhino/prismPilot";
import { isCanonicalKernelEnabled, runCanonical, type CanonicalReply, type CanonicalRequest } from "./canonicalKernel";
import witness from "./canonicalBoxSideWitness.json";

const io = vi.hoisted(() => ({worker:vi.fn(), native:vi.fn(), isTauri:vi.fn()}));
vi.mock("./kernelWorker",()=>({kernelWorker:()=>io.worker}));
vi.mock("./bridge",()=>({isTauriRuntime:io.isTauri}));
vi.mock("@tauri-apps/api/core",()=>({invoke:io.native}));

const envelope = {protocolVersion:1,unit:"m"} as const;
const reply = witness.samples[0]!.reply as unknown as Extract<CanonicalReply,{ok:true}>;
const body = reply.body;
const mesh = {...reply.localMesh,layer:"Default"};
function decoded(json:string) {
  const result=deserializeTomo3DProject(json);
  if (!result.ok) throw Error(result.error);
  return result.project;
}

beforeEach(()=>{
  vi.resetAllMocks();
  vi.stubGlobal("__CANONICAL_KERNEL__",false);
  vi.stubGlobal("__CANONICAL_ARCHIVE_READ__",false);
  io.isTauri.mockReturnValue(false);
  vi.stubGlobal("__PRISM_WASM__",false);
  vi.stubGlobal("__NATIVE_3DM_BOX_DEV__",false);
  io.worker.mockResolvedValue(JSON.stringify(reply));
});
afterEach(()=>vi.unstubAllGlobals());

it.each([5,8,9])("reads an issued canonical schema %i with all legacy flags off",async schemaVersion=>{
  const project=decoded(serializeTomo3DProjectStrict({
    meshes:[mesh],canonicalBodies:[body],
    ...(schemaVersion===9 ? {canonicalDisplayIds:[body.shell.id]} : {}),
    ...(schemaVersion===8 ? {cadLineReferences:readRetainedDxfAssets([{
      id:"dxfref-archive-reference",name:"Grid.dxf",reference:{
        schema:"tomo.dxf-line-reference/1",unit:"m",includeLayers:null,
        layers:[{name:"0",color:[100,100,100],hidden:false,frozen:false,locked:false}],
        definitions:[{name:"Grid",strokes:[{sourceOrdinal:0,layer:0,xy:[0,0,4,1],closed:false}],children:[]}],
        placements:[{sourceOrdinal:2,definition:0,layer:0,affine:[1,0,0,1,40,50,1,3.4]}],
      },
    }])} : {}),
  }));
  expect(project.schemaVersion).toBe(schemaVersion);
  const outcome=await restoreExact(project,()=>true);
  expect(outcome.registry.projectBodies().canonicalBodies).toEqual([body]);
  expect(outcome.registry.scope).toBe(schemaVersion===9 ? "mixed" : "exclusive");
  expect(isCanonicalKernelEnabled()).toBe(false);
  expect(io.worker).toHaveBeenCalledTimes(1);
  expect(io.worker).toHaveBeenCalledWith(JSON.stringify({...envelope,op:"read",body}));
});

it("refuses an unavailable read endpoint without falling back to persisted display",async()=>{
  io.worker.mockResolvedValueOnce(undefined);
  const project=decoded(serializeTomo3DProjectStrict({meshes:[mesh],canonicalBodies:[body]}));
  await expect(restoreExact(project,()=>true)).rejects.toThrow(/kernelUnavailable/);
  expect(io.worker).toHaveBeenCalledTimes(1);
  expect(io.native).not.toHaveBeenCalled();
});

it("rejects an actual serialized mutator supplied by a read-shaped caller",async()=>{
  const request={...envelope,op:"read",body,toJSON:()=>({...envelope,op:"createBox",shellId:"wrong",dims:[1,1,1]})} as const;
  expect(await runCanonical(request)).toMatchObject({ok:false,error:"invalidRequest"});
  expect(io.worker).not.toHaveBeenCalled();
});

it("rejects a different canonical record despite matching shell and placement",async()=>{
  vi.stubGlobal("__CANONICAL_ARCHIVE_READ__",true);
  const stale=structuredClone(reply);
  stale.body.vertices[0]!.point[0]+=0.5;
  io.worker.mockResolvedValueOnce(JSON.stringify(stale));
  expect(await runCanonical({...envelope,op:"read",body})).toMatchObject({ok:false,error:"invalidKernelReply"});
});

it("routes native read only to the dedicated command, never body_command",async()=>{
  io.isTauri.mockReturnValue(true);
  io.native.mockResolvedValueOnce(JSON.stringify(reply));
  const req={...envelope,op:"read",body} as const;
  expect(await runCanonical(req)).toEqual(JSON.parse(JSON.stringify(reply)));
  expect(io.native).toHaveBeenCalledTimes(1);
  expect(io.native).toHaveBeenCalledWith("body_archive_read",{input:JSON.stringify(req)});
  expect(io.worker).not.toHaveBeenCalled();
});

it("does not grant v3 workspace migration through the archive read capability",async()=>{
  const project=decoded(serializeTomo3DProjectStrict({
    meshes:[{...mesh,id:"legacy"}],
    exactBodies:[{version:1,unit:"m",body:{shellId:"legacy",solid:{opaque:true}}}],
  }));
  expect(project.schemaVersion).toBe(3);
  await expect(restoreExact(project,()=>true)).rejects.toThrow(/kernelUnavailable/);
  expect(io.worker).not.toHaveBeenCalled();
});

it.each(["createBox","resizeFace","translate","migrate","exportPlanarStep"])(
  "never transports a %s operation in archive-only mode",async op=>{
    const request={...envelope,op,body} as CanonicalRequest;
    expect(await runCanonical(request)).toMatchObject({ok:false,error:"kernelUnavailable"});
    expect(io.worker).not.toHaveBeenCalled();
    expect(io.native).not.toHaveBeenCalled();
  },
);

it("keeps existing opt-in authoring admission independent from the archive flag",async()=>{
  vi.stubGlobal("__CANONICAL_KERNEL__",true);
  vi.stubGlobal("__CANONICAL_ARCHIVE_READ__",false);
  io.worker.mockResolvedValueOnce(JSON.stringify({...envelope,ok:false,error:"invalidRequest"}));
  const request={...envelope,op:"createBox",shellId:"explicit",dims:[4,3,2]} as const;
  expect(await runCanonical({...request,dims:[4,3,2]})).toMatchObject({ok:false,error:"invalidRequest"});
  expect(io.worker).toHaveBeenCalledTimes(1);
});
