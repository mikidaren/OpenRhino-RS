import {captureExactLayerCreationV2} from "./exactLayerCreationV2";
import {reconcileNativeCurrentLayerV2} from "./workspaceLayers";
import {describe, expect, it, vi} from "vitest";
import {MAX_KERNEL_PROJECT_BYTES} from "./projectSizeProbe";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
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
  it("reuses the admitted file envelope without reparsing the full archive before stage",async()=>{
    const text=await saved(),parse=vi.spyOn(JSON,"parse");
    try{
      const decoded=decodeKernelSessionProjectV2(text);
      if(decoded.kind!=="session")throw Error("no project");
      const dispatch=vi.fn(async(raw:string)=>JSON.parse(raw).op==="stage_open"?stage():read());
      const candidate=await stageColdKernelV2(decoded,dispatch,options);
      expect(candidate.revision).toBe(7);
      expect(JSON.parse(dispatch.mock.calls[0][0]).archive).toBe(archive);
      expect(parse.mock.calls.filter(([input])=>input===text)).toHaveLength(1);
      await expect(stageColdKernelV2({...decoded},dispatch,options)).rejects.toThrow(/admission/);
      expect(dispatch).toHaveBeenCalledTimes(2);
    }finally{parse.mockRestore();}
  });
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
    ]) expect(decodeKernelSessionProjectV2(bad)).toMatchObject({kind:"error"});
  });

  it("rejects oversized projects before parsing", () => {
    expect(decodeKernelSessionProjectV2(" ".repeat(MAX_KERNEL_PROJECT_BYTES+1))).toMatchObject({kind:"error",message:expect.stringMatching(/256 MiB/)});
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

describe("a native-only current layer in an ordinary v2 file",()=>{
  // Names, IDs, parent and appearance of the two admitted native fixture layers.
  const shell=[{name:"Default",color:[150,160,175] as [number,number,number]}];
  const env={id:"49c01664-9be8-5047-9c31-b643e7f04da6",name:"Envelope",parent:null as string|null,material:null,
    color:[33,81,164,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true};
  const glass={...env,id:"d8cfa369-0c1f-5f43-80a6-7132eb00468e",name:"Glazing",parent:env.id,color:[71,174,211,0]};
  const added={...env,id:"e7634aa3-4b5f-4cda-b09c-230d13ec0636",name:"QA-Empty",color:[48,64,80,0]};
  type Layer=typeof env;
  const reply=(l:typeof active,layers:Layer[])=>ok(l,{op:"read",undoDepth:2,redoDepth:1,views:[],documentGraph:{
    status:"ready",unitSystem:2,metresPerUnit:.001,sourceOmissions:[{type_code:268435494,byte_length:12}],
    layers,materials:[],groups:[],definitions:[],objects:[],instances:[],definitionViews:[]}});
  const view=(layers:Layer[])=>projectKernelReadReplyV2(JSON.parse(reply(active,layers)),active);
  const save=(name:string,layers:Layer[],send=(raw:string)=>Promise.resolve(checkpoint()))=>{
    const committed=view(layers);
    return prepareKernelSessionDownloadV2(send,active,()=>({...metadata(),layers:shell,activeLayer:name}),current,()=>committed);
  };
  async function open(text:string,layers:Layer[],calls:string[]){
    return stageColdKernelV2(text,async raw=>{const {op}=JSON.parse(raw);calls.push(op);
      if(op==="stage_open")return stage();if(op==="read")return reply(staged,layers);if(op==="close")return close();throw Error(op);},options);
  }
  it.each([env,glass,added])("preserves the actual $name label, opaque history and native graph without inventing a shell layer",async chosen=>{
    const rows=[env,glass,added],download=await save(chosen.name,rows),file=JSON.parse(download.text);
    expect(file.projectMetadata.layers).toEqual(shell);expect(file.projectMetadata.activeLayer).toBe(chosen.name);
    expect(file.kernelCheckpoint).toBe(archive);
    expect(decodeKernelSessionProjectV2(download.text)).toMatchObject({kind:"session",pendingNativeLayer:chosen.name});
    const calls:string[]=[],opened=await open(download.text,rows,calls);
    expect(calls).toEqual(["stage_open","read"]);expect(opened.nativeActiveLayerId).toBe(chosen.id);
    expect(opened.projectMetadata.layers).toEqual(shell);expect(opened.projectMetadata.activeLayer).toBe(chosen.name);
    expect(opened.projection.documentGraph).toMatchObject({status:"ready",layers:rows,sourceOmissions:[{type_code:268435494,byte_length:12}]});
    expect([opened.projection.undoDepth,opened.projection.redoDepth]).toEqual([2,1]);
  });
  it("keeps a shell Default on its prior route without a native layer reference",async()=>{
    const doc=await save("Default",[env]);expect(decodeKernelSessionProjectV2(doc.text)).not.toHaveProperty("pendingNativeLayer");
    const opened=await open(doc.text,[env],[]);expect(opened.projectMetadata.activeLayer).toBe("Default");expect(opened.nativeActiveLayerId).toBeUndefined();
  });
  it("saves immediately after Undo removed a newly added native-only current layer",async()=>{
    const original={...metadata(),activeLayer:"QA-Empty",layers:shell};
    const prior={...view([env,added])!,revision:6};
    expect(nativeLayerMetadataV2(original,prior,{...active,revision:6}).activeLayer).toBe("QA-Empty");
    const undone=view([env]);
    const activeLayer=reconcileNativeCurrentLayerV2(prior,undone,shell,original.activeLayer);
    expect(activeLayer).toBe("Envelope");
    const session={},owner={};
    const creation=captureExactLayerCreationV2(()=>({session,owner,view:undone,lease:active,
      layerName:activeLayer!,layerVersion:1,workspaceRevision:1,selectionVersion:1,defaultWritable:false}),
      ()=>"00000000-0000-0000-0000-000000000020",true);
    expect(creation.kind).toBe("ready");
    if(creation.kind!=="ready")throw Error(creation.reason);
    const line={type:"line",id:"continued-line",start:{x:0,y:0,z:0},end:{x:2,y:0,z:0}};
    expect(creation.wrap(line,active)).toMatchObject({kind:"ready",command:{type:"document_edit",
      edit:{kind:"create_on_layer",edit:{layer:env.id,geometry:line}}}});
    const send=vi.fn(async()=>checkpoint());
    const download=await prepareKernelSessionDownloadV2(send,active,
      ()=>nativeLayerMetadataV2({...original,activeLayer},undone,active),current,()=>undone);
    expect(send).toHaveBeenCalledTimes(1);
    expect(JSON.parse(download.text)).toMatchObject({kernelCheckpoint:archive,projectMetadata:{activeLayer:"Envelope",layers:[...shell,{name:"Envelope",color:[33,81,164]}]}});
    const reopened=await open(download.text,[env],[]);
    expect(reopened.projectMetadata.activeLayer).toBe("Envelope");
    expect([reopened.projection.undoDepth,reopened.projection.redoDepth]).toEqual([2,1]);
  });
  it("saves an active shell layer after Undo removed its native layer, preserving the checkpoint for cold Redo",async()=>{
    const original={...metadata(),activeLayer:"QA-Empty",layers:[...shell,
      {name:"QA-Empty",color:[48,64,80] as [number,number,number]}]};
    const undone=view([env]);
    const send=vi.fn(async()=>checkpoint());
    const download=await prepareKernelSessionDownloadV2(send,active,
      ()=>nativeLayerMetadataV2(original,undone,active),current,()=>undone);
    expect(send.mock.calls).toHaveLength(1);
    expect(JSON.parse(download.text)).toMatchObject({kernelCheckpoint:archive,
      projectMetadata:{activeLayer:"QA-Empty",layers:original.layers}});
    const calls:string[]=[],opened=await open(download.text,[env],calls);
    expect(calls).toEqual(["stage_open","read"]);
    expect(opened.nativeActiveLayerId).toBeUndefined();
    expect(opened.projectMetadata.activeLayer).toBe("QA-Empty");
    expect(opened.projection.documentGraph).toMatchObject({status:"ready",layers:[env]});
    expect([opened.projection.undoDepth,opened.projection.redoDepth]).toEqual([2,1]);
  });
  it.each(["missing","ambiguous","case only","invalid UUID"] as const)("never writes a checkpoint or adopts a stage with %s layer proof",async fault=>{
    const rows=fault==="ambiguous"?[env,{...glass,parent:null,name:"ENVElOPE"}]:fault==="case only"?[{...env,name:"ENVELOPE"}]:
      fault==="invalid UUID"?[{...env,id:"Envelope"}]:[];
    const send=vi.fn(async()=>checkpoint());await expect(save("Envelope",rows,send)).rejects.toThrow(/layer/i);
    expect(send).not.toHaveBeenCalled();
    // A bad external name cannot be verified by synchronous JSON framing. It
    // must fail after the independent staged Rust read and retire that owner.
    const {text}=await save("Envelope",[env]);const calls:string[]=[];
    await expect(open(text,rows,calls)).rejects.toThrow(/layer/i);expect(calls).toEqual(["stage_open","read","close"]);
  });
  it("keeps Ghost rejected, even if the shell metadata looks otherwise valid",async()=>{
    const text=await saved(),bad=text.replace('"activeLayer":"Default"','"activeLayer":"Ghost"'),calls:string[]=[];
    expect(decodeKernelSessionProjectV2(bad)).toMatchObject({kind:"session",pendingNativeLayer:"Ghost"});
    await expect(open(bad,[env],calls)).rejects.toThrow(/layer/i);expect(calls).toEqual(["stage_open","read","close"]);
  });
  it("rejects even a replacement view with the same numeric revision while the checkpoint is in flight",async()=>{
    let published=view([env]);const d=deferred();
    const task=prepareKernelSessionDownloadV2(()=>d.wait,active,()=>({...metadata(),layers:shell,activeLayer:env.name}),current,()=>published);
    published=view([env]);d.send(checkpoint());await expect(task).rejects.toThrow(/changed/i);
  });
});


it("ordinary staged open publishes only a fully assembled committed page set and never rereads already loaded geometry",async()=>{
  const text=await saved(),ids=Array.from({length:300},(_,i)=>`p-${i}`),calls:string[]=[];
  const dispatch=vi.fn(async(raw:string)=>{const r=JSON.parse(raw);calls.push(r.op);
    if(r.op==="stage_open")return stage();
    if(r.op==="read_display_index")return ok(staged,{op:r.op,undoDepth:4,redoDepth:1,rootBoundsFrame:"session_world_metres",definitionBoundsFrame:"definition_local_metres",definitionMembers:[],roots:ids.map((entityId,i)=>({entityId,kind:"point",bounds:{min:[i,0,0],max:[i,0,0]}}))});
    if(r.op==="read_display_page")return ok(staged,{op:r.op,undoDepth:4,redoDepth:1,definitionViews:[],views:r.entityIds.map((entityId:string)=>({entityId,display:{kind:"point",status:"ready",point:{x:Number(entityId.split("-")[1]),y:0,z:0}}}))});
    if(r.op==="read")return read();if(r.op==="close")return close();throw Error(r.op);
  });
  const key={},visible=vi.fn(async(_frame:import("./kernelReadProjectionV2").NativeDisplayPreviewFrameV2)=>{}),closed=vi.fn(),preview=async()=>({desired:()=>({key,ids:[ids[0]]}),present:visible,progress:vi.fn(),cancelled:()=>false,fullFallback:()=>false,close:closed});
  const candidate=await stageColdKernelV2(text,dispatch,{...options,openingPreview:preview});
  expect(calls).toEqual(["stage_open","read_display_index","read_display_page","read_display_page","read_display_page"]);
  expect(candidate.projection.pointCaches?.map(p=>p.entityId)).toEqual(ids);expect(visible).toHaveBeenCalledTimes(1);expect(closed).toHaveBeenCalledTimes(1);
  expect(visible.mock.calls[0][0].projection.pointCaches).toHaveLength(1);
});
