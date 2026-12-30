import {describe,expect,it,vi} from "vitest";
import {makeEngineeringStageBridge,type Manifest,type Profession,type Stage} from "./stageBridge";
import type {invoke} from "@tauri-apps/api/core";
const uuid=(n:number)=>"00000000-0000-4000-8000-"+String(n).padStart(12,"0");
const sha=(s:string)=>s.repeat(64);
const professions:Profession[]=["planning","architecture","landscape","construction"];
const doc=uuid(77);
function manifest(generation=1):Manifest{return {schema:"tomo.profession-project/1",bundleId:uuid(1),generation,
  sections:professions.map((profession,i)=>({profession,projectId:uuid(i+2),byteLength:1024,sha256:sha("a")})),anchors:[]};}
function stage(m:Manifest,branchOnly=false):Stage{return {manifest:m,profession:"architecture",documentId:doc,revision:7,
  ...(branchOnly?{branchOnly}:{}),metadataJson:"{}",ifcSourcesJson:null,anchorEndpoints:[]};}
const args={documentId:doc,projectId:uuid(3)};
const save={documentId:doc,expectedRevision:8,metadataJson:"{}"};
describe("engineering stage authority adapter",()=>{
  it("projects a correlated staged native receipt and sends the real native save",async()=>{
    const m=manifest(),next=manifest(2);next.sections[1]!.sha256=sha("b");
    const call=vi.fn(async(command:string)=>command.endsWith("profession_open_v1")?stage(m):next);
    const s=makeEngineeringStageBridge({mode:"working",profession:"architecture",manifest:m},call as unknown as typeof invoke);
    expect(await s.invokeLibrary("project_library_stage_v1",args)).toEqual({...args,revision:7,metadataJson:"{}"});
    expect(await s.invokeLibrary("project_library_save_v1",save)).toEqual({...args,revision:8});
    expect(call.mock.calls.map(x=>x[0])).toEqual(["project_library_profession_open_v1","project_library_profession_save_v1"]);
    expect(s.bridge.getStage()?.manifest.generation).toBe(2);
  });
  it("closes only an acknowledged stage with stale manifest before transport registration",async()=>{
    const m=manifest();const stale=manifest(2);
    const call=vi.fn(async(command:string)=>command.endsWith("profession_open_v1")?stage(stale):undefined);
    const s=makeEngineeringStageBridge({mode:"working",profession:"architecture",manifest:m},call as unknown as typeof invoke);
    await expect(s.invokeLibrary("project_library_stage_v1",args)).rejects.toThrow(/changed/);
    expect(call).toHaveBeenLastCalledWith("project_library_profession_close_v1",{documentId:doc,expectedRevision:7});
    expect(s.bridge.getStage()).toBeUndefined();
  });
  it("does not close a mismatched uncorrelated document",async()=>{
    const m=manifest();const call=vi.fn(async()=>({...stage(m),documentId:uuid(88)}));
    const s=makeEngineeringStageBridge({mode:"working",profession:"architecture",manifest:m},call as unknown as typeof invoke);
    await expect(s.invokeLibrary("project_library_stage_v1",args)).rejects.toThrow(/receipt/);
    expect(call).toHaveBeenCalledTimes(1);
  });
  it("preserves a private branch on save and issues only an explicitly scoped commit",async()=>{
    const m=manifest(),commit={commitSha256:sha("c"),baseManifestSha256:sha("b"),commit:{projectId:uuid(3),profession:"architecture"}};
    const call=vi.fn(async(command:string)=>command.endsWith("open_branch_v1")?stage(m,true):command.endsWith("commit_v1")?commit:m);
    const s=makeEngineeringStageBridge({mode:"disciplineBranch",profession:"architecture",manifest:m,manifestSha256:sha("b")},call as unknown as typeof invoke);
    await s.invokeLibrary("project_library_stage_v1",args);
    await s.invokeLibrary("project_library_save_v1",save);
    expect(s.bridge.getStage()?.manifest.generation).toBe(1);
    const result=await s.bridge.issue({expectedRevision:8,dependencies:[],references:[]},async()=>{
      const receipt=await s.invokeLibrary("project_library_save_v1",save) as {projectId:string};return receipt.projectId;
    });
    expect(result).toEqual(commit);
    expect(call.mock.calls.map(x=>x[0])).toEqual(["project_library_discipline_open_branch_v1","project_library_profession_save_v1","project_library_discipline_commit_v1"]);
  });
  it("adopts a historical manifest solely via the exact verified release pin",async()=>{
    const current=manifest(3),historical=manifest(2);
    const descriptor={mode:"releaseCheckout" as const,manifest:current,profession:"architecture" as const,releaseNumber:"R1",releaseSha256:sha("d"),versionSha256:sha("e"),manifestSha256:sha("f")};
    const result={receipt:{releaseSha256:sha("d"),release:{versionSha256:sha("e"),professionManifestSha256:sha("f")}},stage:stage(historical,true)};
    const call=vi.fn(async()=>result);
    const s=makeEngineeringStageBridge(descriptor,call as unknown as typeof invoke);
    await s.invokeLibrary("project_library_stage_v1",args);
    expect(s.bridge.getStage()?.manifest.generation).toBe(2);
    const persist=vi.fn(async()=>uuid(3));
    await expect(s.bridge.issue({expectedRevision:7,dependencies:[],references:[]},persist)).rejects.toThrow(/historical copies/);
    expect(persist).not.toHaveBeenCalled();
  });
});
