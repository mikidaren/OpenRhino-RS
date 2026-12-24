import {describe, expect, it, vi} from "vitest";
import {captureMetadata,nativeLayerMetadataV2,decodeKernelSessionProjectV2,prepareKernelSessionDownloadV2,stageColdKernelV2} from "./kernelSessionProjectHostV2";

const active = {documentId:"active-life", revision:7};
const staged = {documentId:"fresh-life", revision:7};
const archive = "{\"format\":\"tomo.session-replay/1\",\"unknownToJs\":18446744073709551615}\n";
const current = () => true;
const metadata = () => ({name:"Level 03", meshes:[], curves:[]});
const ok = (lease: typeof active, result: Record<string,unknown>) => JSON.stringify({protocolVersion:2,ok:true,...lease,result});
const checkpoint = () => ok(active,{op:"checkpoint",archive});
const read = (lease = staged) => ok(lease,{op:"read",undoDepth:4,redoDepth:1,views:[]});
const stage = () => ok(staged,{op:"stage_open"});
const close = (lease = staged) => ok(lease,{op:"close"});
const options = {documentId:staged.documentId,chordTolerance:0.001,current};
const deferred = () => {
  let send!:(text:string)=>void;
  const wait=new Promise<string>(resolve=>{send=resolve;});
  return {send,wait};
};
async function saved() {
  return (await prepareKernelSessionDownloadV2(async()=>checkpoint(),active,metadata,current)).text;
}

describe("v2 project host", () => {
  it("downloads opaque Rust bytes and scene-free metadata at one revision", async () => {
    const dispatch=vi.fn(async (_raw:string)=>checkpoint());
    const download=await prepareKernelSessionDownloadV2(dispatch,active,metadata,current);
    expect(JSON.parse(dispatch.mock.calls[0][0])).toEqual({protocolVersion:2,op:"checkpoint",documentId:active.documentId,expectedRevision:7});
    expect(decodeKernelSessionProjectV2(download.text)).toMatchObject({kind:"session",archive:{
      app:"TOMO3D",schemaVersion:"tomo3d.project.kernel-session/2",kernelRevision:7,kernelCheckpoint:archive,
      projectMetadata:{name:"Level 03",meshes:[],curves:[]},
    }});
    expect(download.current()).toBe(true);
  });

  it("keeps ordinary and v1 archives outside v2; unknown v2-like framing fails closed", () => {
    expect(decodeKernelSessionProjectV2('{"app":"TOMO3D","schemaVersion":2}')).toEqual({kind:"legacy"});
    expect(decodeKernelSessionProjectV2('{"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/1","kernelCheckpoint":{}}')).toEqual({kind:"legacy"});
    expect(decodeKernelSessionProjectV2('{"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/3"}')).toMatchObject({kind:"error"});
  });

  it("keeps the native-history checkpoint opaque on Save and cold Open", async () => {
    // Synthetic transport witness, not a substitute for Rust validation.
    const coreHistory = '{"schema":"tomo.session-history/1","revision":7,"cursor":4,"allocated":["retired-曲線"]}\n';
    const dispatch=vi.fn(async(raw:string)=>{
      switch(JSON.parse(raw).op){
        case "checkpoint": return ok(active,{op:"checkpoint",archive:coreHistory});
        case "stage_open": return stage();
        default: return read();
      }
    });
    const download=await prepareKernelSessionDownloadV2(dispatch,active,metadata,current);
    const candidate=await stageColdKernelV2(download.text,dispatch,options);
    expect(JSON.parse(dispatch.mock.calls[1][0])).toEqual({
      protocolVersion:2,op:"stage_open",documentId:staged.documentId,archive:coreHistory,
    });
    expect(candidate.projection).toMatchObject({undoDepth:4,redoDepth:1});
  });

  it("rejects duplicate keys, unsafe revisions and smuggled mesh ownership", async () => {
    const text=await saved();
    for(const bad of [
      text.replace('"kernelRevision":7','"kernelRevision":8,"kernelRevision":7'),
      text.replace('"name":"Level 03"','"name":"discarded","name":"Level 03"'),
      text.replace('"kernelRevision":7','"kernelRevision":9007199254740992'),
      text.replace('"meshes":[]','"meshes":[{}]'),
      text.replace('"activeLayer":"Default"','"activeLayer":"Ghost"'),
    ]) expect(decodeKernelSessionProjectV2(bad)).toMatchObject({kind:"error"});
  });

  it("rejects oversized UTF-8 projects before parsing", () => {
    expect(decodeKernelSessionProjectV2("é".repeat(32*1024*1024+1))).toMatchObject({kind:"error",message:expect.stringMatching(/64 MiB/)});
  });

  it("rejects unsupported metadata before asking Rust", async () => {
    const dispatch=vi.fn(async()=>checkpoint());
    await expect(prepareKernelSessionDownloadV2(dispatch,active,
      ()=>({...metadata(),groups:[{name:"belongs to another scene",ids:[]}]}),current)).rejects.toThrow(/metadata.*groups/i);
    await expect(prepareKernelSessionDownloadV2(dispatch,active,()=>({...metadata(),activeLayer:"Ghost"}),current)).rejects.toThrow(/metadata/i);
    expect(dispatch).not.toHaveBeenCalled();
  });

  it("refuses changed metadata, lost lease and wrong checkpoint revision", async () => {
    const pending=deferred();let name="first",live=true;
    const readState=()=>({name});
    const draft=prepareKernelSessionDownloadV2(async()=>pending.wait,active,readState,()=>live);
    name="later";pending.send(checkpoint());
    await expect(draft).rejects.toThrow(/changed/);
    const prepared=await prepareKernelSessionDownloadV2(async()=>checkpoint(),active,readState,()=>live);
    live=false;expect(prepared.current()).toBe(false);
    await expect(prepareKernelSessionDownloadV2(async()=>ok({...active,revision:8},{op:"checkpoint",archive}),active,readState,current)).rejects.toThrow(/receipt/i);
  });

  it("returns Rust checkpoint errors unchanged", async () => {
    const dispatch=async()=>JSON.stringify({protocolVersion:2,ok:false,error:{code:"checkpointIncompatible",message:"Kernel build changed"}});
    await expect(prepareKernelSessionDownloadV2(dispatch,active,metadata,current)).rejects.toMatchObject({code:"checkpointIncompatible",message:"Kernel build changed"});
  });

  it("stages under a new incarnation, reads committed state, and exposes idempotent retirement", async () => {
    const dispatch=vi.fn(async(raw:string)=>{
      switch(JSON.parse(raw).op){case "stage_open":return stage();case "read":return read();default:return close();}
    });
    const pending=await stageColdKernelV2(await saved(),dispatch,options);
    expect(dispatch.mock.calls.map(([raw])=>JSON.parse(raw))).toEqual([
      {protocolVersion:2,op:"stage_open",documentId:staged.documentId,archive},
      {protocolVersion:2,op:"read",documentId:staged.documentId,expectedRevision:7,chordTolerance:0.001},
    ]);
    expect(pending).toMatchObject({...staged,projectMetadata:{name:"Level 03"},projection:{...staged,undoDepth:4,redoDepth:1,caches:[]}});
    expect(pending.current()).toBe(true);
    await Promise.all([pending.retire(),pending.retire()]);
    expect(pending.current()).toBe(false);
    expect(JSON.parse(dispatch.mock.calls[2][0])).toEqual({protocolVersion:2,op:"close",documentId:staged.documentId,expectedRevision:7});
    expect(dispatch).toHaveBeenCalledTimes(3);
  });

  it("does not stage stale tickets or retire rejected/wrongly correlated incarnations", async () => {
    const text=await saved(),dispatch=vi.fn(async(_raw:string)=>stage());
    await expect(stageColdKernelV2(text,dispatch,{...options,current:()=>false})).rejects.toThrow(/superseded/i);
    expect(dispatch).not.toHaveBeenCalled();
    dispatch.mockResolvedValueOnce(JSON.stringify({protocolVersion:2,ok:false,error:{code:"invalidCheckpoint",message:"Bad Rust sequence"}}));
    await expect(stageColdKernelV2(text,dispatch,options)).rejects.toMatchObject({code:"invalidCheckpoint"});
    dispatch.mockResolvedValueOnce(ok(active,{op:"stage_open"}));
    await expect(stageColdKernelV2(text,dispatch,options)).rejects.toThrow(/receipt/i);
    expect(dispatch.mock.calls.map(([raw])=>JSON.parse(raw).op)).toEqual(["stage_open","stage_open"]);
  });

  it("closes only a known staged session when cancellation wins Rust replay", async () => {
    const text=await saved(),pause=deferred();
    const dispatch=vi.fn(async(raw:string)=>JSON.parse(raw).op==="stage_open"?pause.wait:close());
    let live=true;
    const pending=stageColdKernelV2(text,dispatch,{...options,current:()=>live});
    live=false;pause.send(stage());
    await expect(pending).rejects.toThrow(/superseded/i);
    expect(dispatch.mock.calls.map(([raw])=>JSON.parse(raw))).toEqual([
      {protocolVersion:2,op:"stage_open",documentId:staged.documentId,archive},
      {protocolVersion:2,op:"close",documentId:staged.documentId,expectedRevision:7},
    ]);
  });

  it("closes a known replay success when the full read is stale", async () => {
    const dispatch=vi.fn(async(raw:string)=>{
      switch(JSON.parse(raw).op){case "stage_open":return stage();case "read":return read({...staged,revision:8});default:return close();}
    });
    await expect(stageColdKernelV2(await saved(),dispatch,options)).rejects.toThrow(/read.*receipt/i);
    expect(dispatch.mock.calls.map(([raw])=>JSON.parse(raw).op)).toEqual(["stage_open","read","close"]);
  });

  it("retires a known stage at its actual revision if framing was tampered with", async () => {
    const actual={...staged,revision:8};
    const dispatch=vi.fn(async(raw:string)=>JSON.parse(raw).op==="stage_open"?ok(actual,{op:"stage_open"}):close(actual));
    await expect(stageColdKernelV2(await saved(),dispatch,options)).rejects.toThrow(/saved revision/i);
    expect(JSON.parse(dispatch.mock.calls[1][0])).toEqual({protocolVersion:2,op:"close",documentId:staged.documentId,expectedRevision:8});
  });
});

it("saves active native Walls using real presentation data, without graph copies or geometry writes",async()=>{
  const original={...metadata(),activeLayer:"Walls",layers:[{name:"Default",color:[10,20,30] as [number,number,number]}]};
  const view:Parameters<typeof nativeLayerMetadataV2>[1]={...active,caches:[],curveCaches:[],pointCaches:[],unavailable:[],undoDepth:2,redoDepth:0,documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],objects:[],instances:[],groups:[],materials:[],definitions:[],definitionViews:[],layers:[{name:"Walls",id:"native-walls",parent:null,color:[30,60,90,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true,material:null}]}};
  expect(()=>captureMetadata(original)).toThrow(/activeLayer/);
  const metadataReader=()=>nativeLayerMetadataV2(original,view,active);
  const prepare=await prepareKernelSessionDownloadV2(async()=>checkpoint(),active,metadataReader,current);
  expect(decodeKernelSessionProjectV2(prepare.text)).toMatchObject({kind:"session",archive:{kernelCheckpoint:archive,projectMetadata:{activeLayer:"Walls",layers:[
    {name:"Default",color:[10,20,30]},{name:"Walls",color:[30,60,90]}]}}});
  expect(original.layers).toHaveLength(1);
  expect(()=>nativeLayerMetadataV2(original,view,{...active,revision:8})).toThrow(/changed/);
});
