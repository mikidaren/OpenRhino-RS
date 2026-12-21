import { describe, expect, it, vi } from "vitest";
import { createKernelSessionV2Client } from "./kernelSessionV2";

const raw = (documentId: string, op: string, expectedRevision?: number) =>
  JSON.stringify({ protocolVersion: 2, documentId, op, expectedRevision });
const reply = (documentId: string, op: string, revision: number) =>
  JSON.stringify({ protocolVersion: 2, ok: true, documentId, result: { op }, revision });

function web() {
  const worker = {
    onmessage: null as ((event: { data: unknown }) => void) | null,
    onerror: null as ((event: Event) => void) | null,
    onmessageerror: null as ((event: MessageEvent) => void) | null,
    postMessage: vi.fn(), terminate: vi.fn(),
  };
  const invokeNative = vi.fn();
  const client = createKernelSessionV2Client({ native: false, invokeNative, makeWorker: () => worker as unknown as Worker });
  const respond = (id: number, output: string) => worker.onmessage?.({ data: { id, output } });
  return { worker, client, respond, invokeNative };
}

describe("v2 client", () => {
  it("uses the registered desktop endpoint and returns the original bytes", async () => {
    const input = raw("one", "open"), output = reply("one", "open", 0) + "  ";
    const invokeNative = vi.fn().mockResolvedValue(output), makeWorker = vi.fn();
    const client = createKernelSessionV2Client({ native: true, invokeNative, makeWorker });
    expect(await client.send(input)).toEqual({ kind: "reply", output });
    expect(invokeNative).toHaveBeenCalledWith("kernel_session_command_v2", { request: input });
    expect(makeWorker).not.toHaveBeenCalled();
  });
  it("correlates out-of-order worker messages and refuses a stale local revision before dispatch", async () => {
    const { worker, client, respond, invokeNative } = web();
    const a = client.send(raw("one", "open")), b = client.send(raw("two", "open"));
    respond(2, reply("two", "open", 0));
    respond(99, reply("one", "open", 0));
    respond(1, reply("one", "open", 0));
    expect((await a).kind).toBe("reply"); expect((await b).kind).toBe("reply");
    expect(await client.send(raw("one", "read", 1))).toMatchObject({ kind: "transportError", code: "staleRevision" });
    expect(worker.postMessage).toHaveBeenCalledTimes(2);
    expect(invokeNative).not.toHaveBeenCalled();
  });
  it("quarantines a cancelled in-flight document and ignores its late reply without blocking siblings", async () => {
    const { worker, client, respond } = web();
    const abort = new AbortController();
    const a = client.send(raw("one", "open"), abort.signal);
    const b = client.send(raw("two", "open"));
    abort.abort();
    respond(1, reply("one", "open", 0));
    respond(2, reply("two", "open", 0));
    expect(await a).toMatchObject({ kind: "transportError", code: "cancelled", uncertain: true });
    expect((await b).kind).toBe("reply");
    expect(await client.send(raw("one", "open"))).toMatchObject({ code: "documentQuarantined" });
    expect(worker.postMessage).toHaveBeenCalledTimes(2);
  });
  it("does not dispatch an already-cancelled command or fall back after a native failure", async () => {
    const abort = new AbortController();
    abort.abort();
    const invokeNative = vi.fn().mockRejectedValue(new Error("offline")), makeWorker = vi.fn();
    const client = createKernelSessionV2Client({ native: true, invokeNative, makeWorker });
    expect(await client.send(raw("one", "open"), abort.signal)).toMatchObject({ code: "cancelled", uncertain: false });
    expect(invokeNative).not.toHaveBeenCalled();
    expect(await client.send(raw("one", "open"))).toMatchObject({ code: "kernelUnavailable", uncertain: true });
    expect(makeWorker).not.toHaveBeenCalled();
  });
  it("reports malformed correlated replies as unknown state rather than accepting another document", async () => {
    const { client, respond } = web();
    const pending = client.send(raw("one", "open"));
    respond(1, reply("two", "open", 0));
    expect(await pending).toMatchObject({ code: "invalidReply", uncertain: true });
  });
  it("advances only to the acknowledged Rust revision and quarantines on deadline", async () => {
    vi.useFakeTimers();
    try {
      const { client, respond } = web();
      const opened = client.send(raw("one", "open"));
      respond(1, reply("one", "open", 0));
      await opened;
      const edited = client.send(raw("one", "execute", 0));
      expect(await client.send(raw("one", "read", 0))).toMatchObject({ code: "busy" });
      const changed = JSON.stringify({ protocolVersion: 2, ok: true, documentId: "one", revision: 1,
        result: { op: "execute", reply: { base_revision: 0, revision: 1 } } });
      respond(2, changed);
      expect(await edited).toEqual({ kind: "reply", output: changed });
      expect(await client.send(raw("one", "read", 0))).toMatchObject({ code: "staleRevision" });
      const read = client.send(raw("one", "read", 1));
      await vi.advanceTimersByTimeAsync(30_000);
      expect(await read).toMatchObject({ code: "timedOut", uncertain: true });
      respond(3, reply("one", "read", 1));
      expect(await client.send(raw("one", "read", 1))).toMatchObject({ code: "documentQuarantined" });
    } finally { vi.useRealTimers(); }
  });
});
describe("v2 checkpoint and analytic authoring transport", () => {
  const stage = (documentId: string, archive = "opaque-checkpoint") =>
    JSON.stringify({protocolVersion: 2, documentId, op: "stage_open", archive});
  const analytic = (op: "extrude_profile" | "loft_sections", expectedRevision: number) => JSON.stringify({
    protocolVersion: 2, documentId: "restored", op, expectedRevision,
    ...(op === "extrude_profile"
      ? {profile: {bodyId:"analytic-rim", outer:[{type:"arc", sweepAngle: 6.28}]}}
      : {loft: {bodyId:"analytic-roof", sections:[0,1].map(y=>({degree:1,knots:[0,0,1,1],
        controlPoints:[{position:[0,y,0],weight:1},{position:[1,y,0],weight:1}]}))}}),
  });
  it("keeps a staged document isolated and correlates the restored Rust revision", async () => {
    const {client,respond,worker}=web();
    const source=client.send(raw("source","open"));
    respond(1,reply("source","open",0));
    expect((await source).kind).toBe("reply");
    const opening=client.send(stage("restored"));
    respond(2,reply("restored","stage_open",7));
    expect((await opening).kind).toBe("reply");
    expect(await client.send(raw("restored","read",0))).toMatchObject({code:"staleRevision"});
    expect(await client.send(stage("source"))).toMatchObject({code:"documentAlreadyOpen"});
    const saving=client.send(raw("restored","checkpoint",7));
    const original=JSON.stringify({protocolVersion:2,ok:true,documentId:"restored",revision:7,
      result:{op:"checkpoint",archive:'{"model":"角","entries":[]}'}})+"  ";
    respond(3,original);
    expect(await saving).toEqual({kind:"reply",output:original});
    const read=client.send(raw("source","read",0));
    respond(4,reply("source","read",0));
    expect((await read).kind).toBe("reply");
    expect(worker.postMessage).toHaveBeenCalledTimes(4);
  });
  it.each(["extrude_profile","loft_sections"] as const)("advances %s only on the matching nested Rust CAS receipt",async(op)=>{
    const {client,respond}=web();
    const opening=client.send(stage("restored"));
    respond(1,reply("restored","stage_open",4));
    expect((await opening).kind).toBe("reply");
    const first=client.send(analytic(op,4));
    const edited=(base_revision:number,revision:number)=>JSON.stringify({
      protocolVersion:2,documentId:"restored",ok:true,revision,
      result:{op,reply:{base_revision,revision}},
    });
    respond(2,edited(4,5));
    expect(await first).toEqual({kind:"reply",output:edited(4,5)});
    expect(await client.send(analytic(op,4))).toMatchObject({code:"staleRevision",uncertain:false});
    const broken=client.send(analytic(op,5));
    respond(3,edited(4,6));
    expect(await broken).toMatchObject({code:"invalidReply",uncertain:true});
    expect(await client.send(raw("restored","read",5))).toMatchObject({code:"documentQuarantined"});
  });
  it("rejects blank archives locally and fails closed on malformed checkpoint replies",async()=>{
    const {client,respond,worker}=web();
    expect(await client.send(stage("restored",""))).toMatchObject({code:"invalidRequest",uncertain:false});
    expect(worker.postMessage).not.toHaveBeenCalled();
    const opening=client.send(stage("restored"));
    respond(1,reply("restored","stage_open",2));
    expect((await opening).kind).toBe("reply");
    const saving=client.send(raw("restored","checkpoint",2));
    respond(2,reply("restored","checkpoint",2));
    expect(await saving).toMatchObject({code:"invalidReply",uncertain:true});
  });
});

it("forwards a correlated read-only surface preparation and refuses a changed-revision receipt",async()=>{
  const {client,respond}=web(), doc="surface-scene", op="prepare_surface_feature";
  const opened=client.send(raw(doc,"open"));
  respond(1,reply(doc,"open",0));
  await opened;
  const request=JSON.stringify({protocolVersion:2,documentId:doc,op,expectedRevision:0,
    feature:{type:"sweep1",bodyId:"canopy",rail:"rail",profile:"section"}});
  const response=(revision:number)=>JSON.stringify({protocolVersion:2,documentId:doc,ok:true,revision,
    result:{op,command:{type:"sweep1",id:"canopy"}}});
  const prepared=client.send(request);
  respond(2,response(0));
  expect(await prepared).toEqual({kind:"reply",output:response(0)});
  const invalid=client.send(request);
  respond(3,response(1));
  expect(await invalid).toMatchObject({kind:"transportError",code:"invalidReply",uncertain:true});
});

it("allows exact Offset and capped extrusion receipts only for the armed fresh target",async()=>{
  const {client,respond}=web(),doc="staged-curves",op="prepare_surface_feature";
  const opened=client.send(raw(doc,"open"));respond(1,reply(doc,"open",0));await opened;
  const prepare=(type:string,target:string)=>client.send(JSON.stringify({
    protocolVersion:2,documentId:doc,op,expectedRevision:0,feature:{type,bodyId:target,profile:"source"},
  }));
  const envelope=(command:unknown)=>JSON.stringify({protocolVersion:2,documentId:doc,ok:true,revision:0,result:{op,command}});
  const offset=prepare("offset_curve","offset");
  const line=envelope({type:"line",id:"offset"});
  respond(2,line);
  expect(await offset).toEqual({kind:"reply",output:line});
  const extrude=prepare("extrude_curve","extrusion");
  const body=envelope({type:"import_brep",archive:JSON.stringify({id:"extrusion",schema:"tomo.brep/2"})});
  respond(3,body);
  expect(await extrude).toEqual({kind:"reply",output:body});
  const aWrongTarget=prepare("offset_curve","another-offset");
  respond(4,line);
  expect(await aWrongTarget).toMatchObject({kind:"transportError",code:"invalidReply"});
});

it("correlates native control-point preparation against the sent curve input and rejects a changed control",async()=>{
  const {client,respond}=web(),doc="point-curve",op="prepare_surface_feature";
  const opening=client.send(raw(doc,"open"));respond(1,reply(doc,"open",0));await opening;
  const points=[{x:0,y:0,z:0},{x:1,y:2,z:0},{x:2,y:2,z:0},{x:3,y:0,z:0}];
  const request=JSON.stringify({protocolVersion:2,documentId:doc,op,expectedRevision:0,
    feature:{type:"curve_points",bodyId:"curve-1",mode:"controls",degree:3,closed:false,points}});
  const controls=points.map(p=>[p.x,p.y,p.z,1]);
  const output=(cv:number[][])=>JSON.stringify({protocolVersion:2,documentId:doc,revision:0,ok:true,result:{op,
    command:{type:"nurbs_curve",id:"curve-1",degree:3,knots:[0,0,0,0,1,1,1,1],controls:cv,closed:false}}});
  const sent=client.send(request);respond(2,output(controls));
  expect(await sent).toEqual({kind:"reply",output:output(controls)});
  const changed=client.send(request);respond(3,output(controls.map((p,i)=>i===1?[1,3,0,1]:p)));
  expect(await changed).toMatchObject({kind:"transportError",code:"invalidReply"});
});

it("keeps background checkpoint failures and late replies outside the exact authoring slot",async()=>{
  const {client,respond,worker}=web(),doc="autosave";
  const opening=client.send(raw(doc,"open"));
  respond(1,reply(doc,"open",0));await opening;
  const checkpoint=client.readCheckpoint(raw(doc,"checkpoint",0));
  const editing=client.send(raw(doc,"execute",0));
  expect(worker.postMessage).toHaveBeenCalledTimes(3);
  respond(3,JSON.stringify({protocolVersion:2,ok:true,documentId:doc,revision:1,
    result:{op:"execute",reply:{base_revision:0,revision:1}}}));
  expect((await editing).kind).toBe("reply");
  respond(2,JSON.stringify({protocolVersion:2,ok:true,documentId:doc,revision:0,
    result:{op:"checkpoint",archive:"old"}}));
  expect(await checkpoint).toMatchObject({code:"staleRevision",uncertain:false});
  const broken=client.readCheckpoint(raw(doc,"checkpoint",1));
  respond(4,reply(doc,"checkpoint",1));
  expect(await broken).toMatchObject({code:"invalidReply",uncertain:false});
  expect(await client.readCheckpoint(raw(doc,"close",1))).toMatchObject({code:"invalidRequest",uncertain:false});
  const reading=client.send(raw(doc,"read",1));
  respond(5,reply(doc,"read",1));
  expect((await reading).kind).toBe("reply");
});
