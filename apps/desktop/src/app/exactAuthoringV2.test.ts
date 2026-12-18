import { describe, expect, it } from "vitest";
import { createExactAuthoringV2, type ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelSessionV2TransportReceipt } from "../api/kernelSessionV2";

const id = "exact-incarnation";
function setup() {
  const sent: Record<string, unknown>[] = [];
  let revision = 0;
  let held = false;
  let published: ExactAuthoringLeaseV2 | undefined;
  let failure: "unknown" | "read" | "refused" | "projection" | undefined;
  const controller = createExactAuthoringV2({
    documentId: id, chordTolerance: 0.001,
    client: { send: async (input): Promise<KernelSessionV2TransportReceipt> => {
      const r = JSON.parse(input);
      sent.push(r);
      const raw = (data: unknown): KernelSessionV2TransportReceipt => ({kind:"reply",output:JSON.stringify(data)});
      const frame = () => ({protocolVersion:2,documentId:id,revision});
      if (r.op === "execute" || r.op === "extrude_profile") {
        if (failure === "unknown") return {kind:"transportError",code:"timedOut",uncertain:true};
        if (failure === "refused") return raw({...frame(),ok:false,error:{code:"unsupported"}});
        const base_revision = revision++;
        return raw({...frame(),ok:true,result:{op:r.op,reply:{base_revision,revision}}});
      }
      if (r.op === "checkpoint") {
        if (failure === "unknown") return {kind:"transportError",code:"timedOut",uncertain:true};
        return raw({...frame(),ok:true,result:{op:r.op,archive:"opaque-rust-archive"}});
      }
      if (r.op === "read" && failure === "read") return {kind:"transportError",code:"timedOut",uncertain:true};
      return raw({...frame(),ok:true,result:{op:r.op,views:[]}});
    } },
    project: (_reply, lease) => failure === "projection" ? undefined : lease,
    publish: (projection, lease) => {
      if (projection !== lease) return false;
      published = lease;
      return true;
    },
    leaseOwner: {
      current: () => published,
      holdAuthoring: () => { held = true; },
      releaseAuthoring: () => { held = false; },
    },
  });
  return {controller,sent,held:()=>held,published:()=>published,setPublished:(lease:ExactAuthoringLeaseV2)=>{published=lease;revision=lease.revision;},fail:(f:typeof failure)=>{failure=f;}};
}

describe("v2 authoritative document host",()=>{
  it("reads and publishes full committed snapshots only, under compare-and-swap",async()=>{
    const t=setup(), c=t.controller;
    expect(c.canSave()).toBe(false);
    expect(await c.open()).toMatchObject({kind:"published",revision:0});
    expect(c.canSave()).toBe(true);
    const lease=t.published()!;
    const writing=c.execute(lease,{type:"box"});
    expect(c.canSave()).toBe(false);
    expect(c.canOpenAnother()).toBe(false);
    expect(t.held()).toBe(true);
    expect(await c.execute(lease,{type:"sphere"})).toMatchObject({kind:"rejected",code:"busy"});
    expect(await writing).toMatchObject({kind:"published",revision:1});
    expect(t.held()).toBe(false);
    expect(await c.execute(lease,{type:"box"})).toMatchObject({kind:"rejected",code:"staleRevision"});
    expect(t.sent.map(({op,expectedRevision})=>[op,expectedRevision])).toEqual([
      ["open",undefined],["read",0],["execute",0],["read",1],
    ]);
  });

  it.each(["read","projection","unknown"] as const)("quarantines a %s fault after a dispatched write",async(f)=>{
    const t=setup(), c=t.controller;
    await c.open();
    t.fail(f);
    expect(await c.execute(t.published()!,{type:"box"})).toMatchObject({
      kind:"quarantined",write:f==="unknown"?"unknown":"committed",revision:f==="unknown"?0:1,
    });
    expect(t.published()?.revision).toBe(0);
    expect(c.canSave()).toBe(false);
    expect(c.canOpenAnother()).toBe(false);
    expect(t.held()).toBe(true);
  });

  it("does not quarantine a definitive Rust refusal on the known revision",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    t.fail("refused");
    expect(await c.execute(t.published()!,{type:"box"})).toMatchObject({kind:"rejected",code:"unsupported"});
    expect(t.published()?.revision).toBe(0);
    expect(t.held()).toBe(false);
    expect(c.canSave()).toBe(true);
  });

  it("closes once without reusing the incarnation",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    expect(await c.close()).toMatchObject({kind:"closed"});
    expect(c.canSave()).toBe(false);
    expect(c.canOpenAnother()).toBe(true);
    expect(await c.open()).toMatchObject({kind:"rejected",code:"alreadyUsed"});
    expect(t.sent.map(r=>r.op)).toEqual(["open","read","close"]);
  });
});

describe("v2 recovered authority paths",()=>{
  const detached = (current=()=>true) => {
    let retired=0;
    const candidate={documentId:id,revision:12,projection:{documentId:id,revision:12},
      current,retire:async()=>{retired++;}};
    return {candidate,retired:()=>retired};
  };
  it("atomically adopts a detached candidate, never issues a second Open, then edits at its revision",async()=>{
    const t=setup(), c=t.controller, staged=detached();
    const cold=c.stageOpen(async()=>staged.candidate,(candidate,lease)=>{
      expect(candidate).toBe(staged.candidate);
      t.setPublished(lease); return true;
    });
    expect(await c.open()).toMatchObject({kind:"rejected",code:"busy"});
    expect(await cold).toMatchObject({kind:"published",revision:12});
    expect(staged.retired()).toBe(0);
    expect(t.sent).toEqual([]);
    expect(await c.extrudeProfile(t.published()!,{bodyId:"curved-profile"})).toMatchObject({kind:"published",revision:13});
    expect(t.sent).toMatchObject([
      {op:"extrude_profile",expectedRevision:12,profile:{bodyId:"curved-profile"}},
      {op:"read",expectedRevision:13},
    ]);
  });
  it("retires a valid rejected or stale detached candidate, never a foreign owner",async()=>{
    for(const stillCurrent of [true,false]){
      const t=setup(), staged=detached(()=>stillCurrent);
      expect(await t.controller.stageOpen(async()=>staged.candidate,()=>false)).toMatchObject({kind:"rejected"});
      expect(staged.retired()).toBe(1);
      expect(t.published()).toBeUndefined();
    }
    const t=setup(),d=detached();
    expect(await t.controller.stageOpen(async()=>({...d.candidate,documentId:"different-document"}),()=>false))
      .toMatchObject({kind:"rejected"});
    expect(d.retired()).toBe(0);
  });
  it("serializes save preparation under the exact revision without moving it",async()=>{
    const t=setup(),c=t.controller;
    await c.open();
    const saved=c.checkpoint(t.published()!,async(lease,current,port)=>{
      expect(current()).toBe(true);
      const input=JSON.stringify({protocolVersion:2,op:"checkpoint",...lease,revision:undefined,expectedRevision:lease.revision});
      const raw=await port(input);
      expect(JSON.parse(raw).result.archive).toBe("opaque-rust-archive");
      return {text:"framed project",current};
    });
    expect(c.canSave()).toBe(false);
    expect(await c.execute(t.published()!,{type:"box"})).toMatchObject({kind:"rejected",code:"busy"});
    const receipt=await saved;
    expect(receipt).toMatchObject({kind:"checkpoint",revision:0,prepared:{text:"framed project"}});
    if(receipt.kind!=="checkpoint")throw Error("missing checkpoint");
    expect(receipt.prepared.current()).toBe(true);
    await c.execute(t.published()!,{type:"box"});
    expect(receipt.prepared.current()).toBe(false);
  });
  it("does not permit a save helper to smuggle a mutation; quarantines transport uncertainty",async()=>{
    const t=setup(),c=t.controller;
    await c.open();
    expect(await c.checkpoint(t.published()!,async(_lease,_current,port)=>port(JSON.stringify({
      op:"execute",documentId:id,expectedRevision:0,command:{type:"box"},
    })))).toMatchObject({kind:"rejected"});
    expect(t.sent.map(r=>r.op)).toEqual(["open","read"]);
    expect(c.canSave()).toBe(true);
    t.fail("unknown");
    expect(await c.checkpoint(t.published()!,async(lease,_current,port)=>port(JSON.stringify({
      protocolVersion:2,op:"checkpoint",documentId:lease.documentId,expectedRevision:lease.revision,
    })))).toMatchObject({kind:"quarantined",write:"none",revision:0});
    expect(t.held()).toBe(true);
    expect(c.canSave()).toBe(false);
  });
});
