import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { restoreExact } from "../app/rhino/prismPilot";
import { isCanonicalKernelEnabled, runCanonical, type CanonicalReply, type CanonicalRequest } from "./canonicalKernel";
import witness from "./canonicalBoxSideWitness.json";

const io = vi.hoisted(() => ({worker:vi.fn(), native:vi.fn()}));
vi.mock("./kernelWorker",()=>({kernelWorker:()=>io.worker}));
vi.mock("./bridge",()=>({isTauriRuntime:()=>false}));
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
  vi.stubGlobal("__CANONICAL_ARCHIVE_READ__",true);
  vi.stubGlobal("__PRISM_WASM__",false);
  io.worker.mockResolvedValue(JSON.stringify(reply));
});
afterEach(()=>vi.unstubAllGlobals());

it.each([5,9])("opens an existing canonical schema %i without authoring enabled",async schemaVersion=>{
  const project=decoded(serializeTomo3DProjectStrict({
    meshes:[mesh],canonicalBodies:[body],
    ...(schemaVersion===9 ? {canonicalDisplayIds:[body.shell.id]} : {}),
  }));
  expect(project.schemaVersion).toBe(schemaVersion);
  const outcome=await restoreExact(project,()=>true);
  expect(outcome.registry.projectBodies().canonicalBodies).toEqual([body]);
  expect(outcome.registry.scope).toBe(schemaVersion===9 ? "mixed" : "exclusive");
  expect(isCanonicalKernelEnabled()).toBe(false);
  expect(io.worker).toHaveBeenCalledTimes(1);
  expect(io.worker).toHaveBeenCalledWith(JSON.stringify({...envelope,op:"read",body}));
});

it("refuses a default-disabled canonical archive without falling back to its display cache",()=>{
  vi.stubGlobal("__CANONICAL_ARCHIVE_READ__",false);
  const project=decoded(serializeTomo3DProjectStrict({meshes:[mesh],canonicalBodies:[body]}));
  expect(()=>restoreExact(project,()=>true)).toThrow(/canonical B-Rep kernel/);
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
