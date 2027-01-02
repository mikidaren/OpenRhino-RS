import {readKernelSessionReplyV2} from "../api/kernelSessionReplyV2";
import { describe, expect, it } from "vitest";
import { createExactAuthoringV2, type ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelSessionV2TransportReceipt } from "../api/kernelSessionV2";

const id = "exact-incarnation";
function setup() {
  const sent: Record<string, unknown>[] = [];
  let revision = 0;
  let held = false, admitted = true, releases = 0;
  let published: ExactAuthoringLeaseV2 | undefined;
  let failure: "unknown" | "read" | "refused" | "projection" | "unchanged" | "unexpectedStepWrite" | "unexpectedMeasurementWrite" | "invalidMeasurement" | "wrongCopyIds" | undefined;
  const controller = createExactAuthoringV2({
    documentId: id, chordTolerance: 0.001,
    client: { send: async (input): Promise<KernelSessionV2TransportReceipt> => {
      const r = JSON.parse(input);
      sent.push(r);
      const raw = (data: unknown): KernelSessionV2TransportReceipt => ({kind:"reply",output:JSON.stringify(data)});
      const frame = () => ({protocolVersion:2,documentId:id,revision});
      if (r.op === "copy_bodies_translated") {
        const base_revision=revision++;
        const upserted=failure==="wrongCopyIds"?["unexpected"]:r.transfers.map((transfer:{newBodyId:string})=>transfer.newBodyId);
        return raw({...frame(),ok:true,result:{op:r.op,reply:{base_revision,revision,
          output:{kind:"edited",change:{upserted,removed:[]}}}}});
      }
      if (r.op === "execute" || r.op === "extrude_profile" || r.op === "loft_sections") {
        if (failure === "unknown") return {kind:"transportError",code:"timedOut",uncertain:true};
        if (failure === "refused") return raw({...frame(),ok:false,error:{code:"unsupported"}});
        if (r.command?.type === "export_step" && failure !== "unexpectedStepWrite")
          return raw({...frame(),ok:true,result:{op:r.op,reply:{base_revision:revision,revision,
            output:{kind:"step",text:"ISO-10303-21;\nEND-ISO-10303-21;\n"}}}});
        if (r.command?.type === "mass_properties" || r.command?.type === "distance") {
          const base_revision=revision;
          if(failure==="unexpectedMeasurementWrite")revision++;
          const output=failure==="invalidMeasurement"?{kind:"unchanged"}:r.command.type==="distance"?{kind:"distance",metres:13}:
            {kind:"mass_properties",value:{area:52,volume:24,centroid:{x:1,y:1.5,z:2},
              bounds_min:{x:0,y:0,z:0},bounds_max:{x:2,y:3,z:4}}};
          return raw({...frame(),ok:true,result:{op:r.op,reply:{base_revision,revision,output}}});
        }
        if (failure === "unchanged")
          return raw({...frame(),ok:true,result:{op:r.op,reply:{base_revision:revision,revision,output:{kind:"unchanged"}}}});
        const base_revision = revision++;
        return raw({...frame(),ok:true,result:{op:r.op,reply:{base_revision,revision}}});
      }
      if (r.op === "checkpoint") {
        if (failure === "unknown") return {kind:"transportError",code:"timedOut",uncertain:true};
        return raw({...frame(),ok:true,result:{op:r.op,archive:"opaque-rust-archive"}});
      }
      if (r.op === "read" && failure === "read") return {kind:"transportError",code:"timedOut",uncertain:true};
      const draft=r.boxDraft??r.creationDraft;
      return raw({...frame(),ok:true,result:{op:r.op,views:draft?[{entityId:draft.id??draft.edit?.edit?.geometry?.id,display:{kind:"body",status:"ready"}}]:[]}});
    } },
    project: (_reply, lease) => failure === "projection" ? undefined : lease,
    publish: (projection, lease) => {
      if (projection !== lease) return false;
      published = lease;
      return true;
    },
    leaseOwner: {
      current: () => published,
      holdAuthoring: () => { if(!admitted)return false; held = true; return true; },
      releaseAuthoring: () => { held = false; releases++; },
    },
  });
  return {controller,sent,deny:()=>{admitted=false;},releases:()=>releases,held:()=>held,published:()=>published,setPublished:(lease:ExactAuthoringLeaseV2)=>{published=lease;revision=lease.revision;},fail:(f:typeof failure)=>{failure=f;}};
}

describe("v2 authoritative document host",()=>{
  it("lets a click supersede a read-only pencil preview without holding the store",async()=>{
    const t=setup(),c=t.controller;
    await c.open();
    const lease=t.published()!,stroke={type:"super_line",id:"s",start:{x:0,y:0,z:0},end:{x:1,y:0,z:0}};
    const hover=c.peekPencil(lease,stroke);
    expect(t.held()).toBe(false);
    expect(t.sent[t.sent.length-1]).toMatchObject({op:"read",pencil:stroke,expectedRevision:0});
    const write=c.execute(lease,stroke);
    expect(await hover).toBeUndefined();
    expect(await write).toMatchObject({kind:"published",revision:1});
    expect(t.sent.map(r=>r.op)).toEqual(["open","read","read","execute","read"]);
  });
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
    expect(await c.loftSections(t.published()!,{bodyId:"rational-roof"})).toMatchObject({kind:"published",revision:14});
    expect(t.sent).toMatchObject([
      {op:"extrude_profile",expectedRevision:12,profile:{bodyId:"curved-profile"}},
      {op:"read",expectedRevision:13},
      {op:"loft_sections",expectedRevision:13,loft:{bodyId:"rational-roof"}},
      {op:"read",expectedRevision:14},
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
      expect(readKernelSessionReplyV2(raw).result.archive).toBe("opaque-rust-archive");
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
describe("v2 Store mutation admission and read-only receipts",()=>{
  it("does not dispatch, release, or quarantine if Store denies mutation admission",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    t.deny();
    expect(await c.execute(t.published()!,{type:"box"})).toEqual({kind:"rejected",code:"busy"});
    expect(await c.extrudeProfile(t.published()!,{bodyId:"test"})).toEqual({kind:"rejected",code:"busy"});
    expect(t.sent.map(r=>r.op)).toEqual(["open","read"]);
    expect(t.releases()).toBe(0);
    expect(c.canSave()).toBe(true);
  });
  it("keeps an unchanged Rust write at the published revision without read, Store accept or quarantine",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    t.fail("unchanged");
    expect(await c.execute(t.published()!,{type:"box"})).toEqual({kind:"unchanged",revision:0});
    expect(t.sent.map(r=>r.op)).toEqual(["open","read","execute"]);
    expect(t.releases()).toBe(1);
    expect(c.canSave()).toBe(true);
  });
  it("exports STEP from a typed read-only reply without hold, publication, or extra read",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    t.deny();
    expect(await c.queryStep(t.published()!,"exact-body","ap214")).toEqual({
      kind:"step",revision:0,text:"ISO-10303-21;\nEND-ISO-10303-21;\n",
    });
    expect(t.sent).toMatchObject([{op:"open"},{op:"read"},{op:"execute",expectedRevision:0,
      command:{type:"export_step",entity:"exact-body",schema:"ap214"}}]);
    expect(t.releases()).toBe(0);
    expect(c.canSave()).toBe(true);
  });
  it("refuses a correlated export that falsely reports a committed change instead of STEP bytes",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    t.fail("unexpectedStepWrite");
    expect(await c.queryStep(t.published()!,"exact-body")).toMatchObject({kind:"quarantined",write:"committed",revision:1});
    expect(t.published()?.revision).toBe(0);
    expect(c.canSave()).toBe(false);
  });
});


function previewFixture(curveChange?:string[],docChange?:Record<string,unknown>){
  const sent:any[]=[];
  let revision=0,generation=0,edits=0,held=false,view:ExactAuthoringLeaseV2|undefined;
  let bodyAvailable=true,malformedLease=false,failCommit=false,abortCreate:AbortController|undefined;
  let refusal:{message:string;revision?:number}|undefined;
  const previewChanges={upserted:curveChange??["wall"],removed:[],...docChange};
  const controller=createExactAuthoringV2({
    documentId:id,chordTolerance:.001,
    client:{async send(input,signal){
      const request=JSON.parse(input);sent.push(request);
      const base=revision, reply=(result:unknown)=>({kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,documentId:id,revision,result})} as const);
      const executed=(output:unknown)=>reply({op:"execute",reply:{base_revision:base,revision,output}});
      if(request.op==="open"||request.op==="close")return reply({op:request.op});
      if(request.op==="read")return reply({op:"read",views:request.previewLease
        ?[{entityId:curveChange?"corner":"wall",display:{kind:curveChange?"curve":"body",status:bodyAvailable?"ready":"unavailable"}}]:[]});
      if(request.command.type==="preview"){
        if(refusal)return {kind:"reply",output:JSON.stringify({ok:false,protocolVersion:2,documentId:id,revision:refusal.revision??revision,error:{code:"invalidParameter",message:refusal.message}})} as const;
        const lease={owner:request.command.owner,session:"opaque-native",base_revision:revision,generation:++generation};
        if(signal?.aborted)throw Error("preview must not abandon sent transient write");
        abortCreate?.abort();
        return executed({kind:"preview",change:previewChanges,lease:malformedLease?{...lease,base_revision:4}:lease});
      }
      if(request.command.type==="cancel_preview")return executed({kind:"preview_cancelled"});
      if(request.command.type==="commit_preview"){
        if(failCommit)return {kind:"transportError",code:"timedOut",uncertain:true};
        revision++;edits++;return executed({kind:"edited",change:previewChanges});
      }
      throw Error("unexpected wire command");
    }},
    project:(data,lease)=>({lease,data}),
    publish:(projection,lease)=>{if(projection.lease!==lease)return false;view=lease;return true;},
    leaseOwner:{current:()=>view,holdAuthoring:()=>{held=true;return true;},releaseAuthoring:()=>{held=false;}},
  });
  return {controller,sent,expected:()=>view!,held:()=>held,edits:()=>edits,detach:()=>{view=undefined;},
    unavailable:()=>{bodyAvailable=false;},malform:()=>{malformedLease=true;},
    breakCommit:()=>{failCommit=true;},refusePreview:(message:string,revision?:number)=>{refusal={message,revision};},abortDuringCreate:(a:AbortController)=>{abortCreate=a;}};
}
const pull={type:"push_pull",target:{body:"wall",face:"f1"},signed_distance:.25};

describe("v2 detached viewport previews",()=>{
  it("reads only the advertised corner connector and retires native preview without committing",async()=>{
    const t=previewFixture(["line-a","corner","line-b"]);await t.controller.open();
    const edit={type:"curve_edit",edits:[{operation:"fillet_2d_directed",incoming:"line-a",outgoing:"line-b",connector:"corner",extend:true,radius:1,chart:{
      origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
    }}]} as const;
    const result=await t.controller.peekCornerConnector(t.expected(),"corner",edit);
    expect(result).toMatchObject({kind:"projection",projection:{lease:{revision:0}}});
    expect(t.sent.slice(2)).toMatchObject([{op:"execute",command:{type:"preview",edit}},
      {op:"read",entityId:"corner",previewLease:{generation:1}},
      {op:"execute",command:{type:"cancel_preview"}}]);
    expect(t.edits()).toBe(0);expect(t.held()).toBe(false);expect(t.controller.canSave()).toBe(true);
    const unexpected=previewFixture(["other-entity","corner"]);await unexpected.controller.open();
    expect(await unexpected.controller.peekCornerConnector(unexpected.expected(),"corner",edit))
      .toEqual({kind:"rejected",code:"invalidPreviewTarget"});
    expect(unexpected.sent.slice(2)).toMatchObject([{op:"execute",command:{type:"preview"}},
      {op:"execute",command:{type:"cancel_preview"}}]);
  });
  it("holds authority and commits exactly one marked repaint, never publishing transient geometry",async()=>{
    const t=previewFixture(),c=t.controller; await c.open();
    const initial=t.expected(),p=await c.previewEdit(initial,"gesture","wall",pull);
    if(p.kind!=="preview")throw Error("expected detached preview");
    expect(t.expected()).toBe(initial);
    expect(t.edits()).toBe(0);
    expect(c.canSave()).toBe(false);
    expect(t.held()).toBe(true);
    expect(await c.execute(initial,{type:"undo"})).toMatchObject({kind:"rejected",code:"previewActive"});
    expect(await c.commitPreview(initial,p.lease)).toMatchObject({kind:"rejected",code:"previewNotRendered"});
    expect(c.markPreviewRendered(initial,{...p.lease})).toBe(false);
    expect(c.markPreviewRendered(initial,p.lease)).toBe(true);
    expect(await c.commitPreview(initial,p.lease)).toMatchObject({kind:"published",revision:1});
    expect(t.edits()).toBe(1);
    expect(t.held()).toBe(false);
    expect(c.canSave()).toBe(true);
    expect(t.sent[3]).toMatchObject({op:"read",entityId:"wall",expectedRevision:0,previewLease:{generation:1}});
    expect(t.sent[5]).toMatchObject({op:"read",expectedRevision:1});
    expect(t.sent[5]).not.toHaveProperty("previewLease");
    expect((await c.commitPreview(initial,p.lease)).kind).toBe("rejected");
  });
  it("invalidates superseded and forged previews and cleanly cancels a known lease",async()=>{
    const t=previewFixture(),c=t.controller;await c.open();
    const initial=t.expected(),p1=await c.previewEdit(initial,"gesture","wall",pull);
    if(p1.kind!=="preview")throw Error("expected first preview");
    expect(c.markPreviewRendered(initial,p1.lease)).toBe(true);
    expect(await c.previewEdit(initial,"other","wall",pull)).toMatchObject({kind:"rejected",code:"previewOwned"});
    const p2=await c.previewEdit(initial,"gesture","wall",{...pull,signed_distance:.5});
    if(p2.kind!=="preview")throw Error("expected latest preview");
    expect(await c.commitPreview(initial,p1.lease)).toMatchObject({kind:"rejected",code:"stalePreview"});
    expect(await c.cancelPreview(initial,{...p2.lease})).toMatchObject({kind:"rejected",code:"stalePreview"});
    expect(await c.cancelPreview(initial,p2.lease)).toMatchObject({kind:"unchanged",revision:0});
    expect(t.expected()).toBe(initial); expect(t.edits()).toBe(0);
    expect(t.sent.slice(-1)[0]?.command).toMatchObject({type:"cancel_preview",lease:{generation:2}});
    expect(c.canSave()).toBe(true);
  });
  it("cancels an unavailable repaint and a gesture aborted during the transient request",async()=>{
    for(const scenario of ["unavailable","aborted"] as const){
      const t=previewFixture(),c=t.controller;await c.open();
      const signal=new AbortController();
      if(scenario==="unavailable")t.unavailable();else t.abortDuringCreate(signal);
      expect(await c.previewEdit(t.expected(),"gesture","wall",pull,signal.signal))
        .toMatchObject({kind:"rejected",code:scenario==="aborted"?"cancelled":"invalidPreviewDisplay"});
      expect(t.sent.slice(-1)[0]?.command).toMatchObject({type:"cancel_preview"});
      expect(t.edits()).toBe(0); expect(t.expected().revision).toBe(0); expect(c.canSave()).toBe(true);
    }
  });
  it("quarantines unauthorized preview wire receipts and uncertain commit without publishing",async()=>{
    const a=previewFixture(),b=previewFixture();await a.controller.open();await b.controller.open();
    a.malform();
    expect(await a.controller.previewEdit(a.expected(),"gesture","wall",pull))
      .toMatchObject({kind:"quarantined",write:"none",revision:0});
    const p=await b.controller.previewEdit(b.expected(),"gesture","wall",pull);
    if(p.kind!=="preview")throw Error("expected preview");
    b.controller.markPreviewRendered(b.expected(),p.lease);
    b.breakCommit();
    expect(await b.controller.commitPreview(b.expected(),p.lease))
      .toMatchObject({kind:"quarantined",write:"unknown",revision:0});
    expect(b.expected().revision).toBe(0);
  });
  it("retires a trusted preview even after the owning Store detached",async()=>{
    const t=previewFixture(),c=t.controller;await c.open();
    const initial=t.expected(),p=await c.previewEdit(initial,"gesture","wall",pull);
    if(p.kind!=="preview")throw Error("expected preview");
    t.detach();
    expect(c.markPreviewRendered(initial,p.lease)).toBe(false);
    expect(await c.cancelPreview(initial,p.lease)).toMatchObject({kind:"unchanged",revision:0});
    expect(t.sent.slice(-1)[0]?.command).toMatchObject({type:"cancel_preview"});
    expect(t.edits()).toBe(0);
  });
  it("refuses a direct generic Preview command",async()=>{
    const t=previewFixture(),c=t.controller;await c.open();
    const count=t.sent.length;
    expect(await c.execute(t.expected(),{type:"preview",owner:"gesture",base_revision:0,edit:pull}))
      .toMatchObject({kind:"rejected",code:"previewApiRequired"});
    expect(t.sent).toHaveLength(count);
  });
});

describe("v2 exact read-only measurement authority",()=>{
  const intent={kind:"body",metric:"area",entityId:"analytic"} as const;
  it("queries one exact body and exact points without publishing or holding an edit lease",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    const lease=t.published()!, before=t.releases();
    const measuring=c.queryMeasurement(lease,intent);
    expect(t.held()).toBe(false);
    expect(c.canSave()).toBe(false);
    expect(await c.execute(lease,{type:"box"})).toMatchObject({kind:"rejected",code:"busy"});
    expect(await measuring).toMatchObject({kind:"measurement",revision:0,measurement:{kind:"body",metric:"area",
      value:{areaM2:52,volumeM3:24}}});
    expect(await c.queryMeasurement(lease,{kind:"distance",start:{x:0,y:0,z:0},end:{x:3,y:4,z:12}}))
      .toMatchObject({kind:"measurement",revision:0,measurement:{kind:"distance",metres:13}});
    expect(t.published()).toBe(lease);
    expect(t.releases()).toBe(before);
    expect(t.sent.map(({op,expectedRevision,command})=>[op,expectedRevision,command])).toEqual([
      ["open",undefined,undefined],["read",0,undefined],
      ["execute",0,{type:"mass_properties",entity:"analytic"}],
      ["execute",0,{type:"distance",start:{x:0,y:0,z:0},end:{x:3,y:4,z:12}}],
    ]);
    expect(c.canSave()).toBe(true);
  });

  it("refuses invalid, stale, cancelled and unsupported queries without publishing",async()=>{
    const t=setup(), c=t.controller;
    await c.open();
    const lease=t.published()!, abort=new AbortController();
    abort.abort();
    expect(await c.queryMeasurement(lease,intent,abort.signal)).toMatchObject({kind:"rejected",code:"cancelled"});
    expect(await c.queryMeasurement({...lease,revision:1},intent)).toMatchObject({kind:"rejected",code:"staleRevision"});
    expect(await c.queryMeasurement(lease,{...intent,entityId:""})).toMatchObject({kind:"rejected",code:"invalidRequest"});
    expect(t.sent).toHaveLength(2);
    t.fail("refused");
    expect(await c.queryMeasurement(lease,intent)).toMatchObject({kind:"rejected",code:"unsupported"});
    t.fail("invalidMeasurement");
    expect(await c.queryMeasurement(lease,intent)).toMatchObject({kind:"rejected",code:"invalidMeasurementReply"});
    expect(t.published()).toBe(lease);
    expect(c.canSave()).toBe(true);
  });

  it.each(["unknown","unexpectedMeasurementWrite"] as const)("quarantines %s without substituting a display result",async(f)=>{
    const t=setup(), c=t.controller;
    await c.open();
    const lease=t.published()!;
    t.fail(f);
    expect(await c.queryMeasurement(lease,intent)).toMatchObject({
      kind:"quarantined",write:f==="unknown"?"none":"committed",revision:f==="unknown"?0:1,
    });
    expect(t.published()).toBe(lease);
    expect(c.canSave()).toBe(false);
    expect(t.held()).toBe(true);
    expect(t.sent.map(r=>r.op)).toEqual(["open","read","execute"]);
  });
});

it("holds exact authoring and only publishes a translated copy receipt for the declared destinations",async()=>{
  const transfer={sourceId:"source",newBodyId:"destination",displacement:{x:1,y:2,z:3}};
  const valid=setup();
  await valid.controller.open();
  expect(await valid.controller.copyBodiesTranslated(valid.published()!,[transfer])).toMatchObject({kind:"published",revision:1});
  expect(valid.sent[valid.sent.length-2]?.transfers).toEqual([transfer]);
  expect(valid.sent[valid.sent.length-1]?.op).toBe("read");
  const invalid=setup();
  await invalid.controller.open();
  invalid.fail("wrongCopyIds");
  expect(await invalid.controller.copyBodiesTranslated(invalid.published()!,[transfer])).toMatchObject({kind:"quarantined",write:"unknown"});
  expect(invalid.published()?.revision).toBe(0);
  expect(invalid.sent[invalid.sent.length-1]?.op).toBe("copy_bodies_translated");
});

 it("preserves the definitive sanitized native solid-feature refusal after retiring the previous lease",async()=>{
  const t=previewFixture(),c=t.controller;await c.open();
  const expected=t.expected(),cmd={type:"shell_solid",body:"wall",inward_thickness:.2,boundary:{kind:"sealed",void_shell:"void"}};
  expect((await c.previewEdit(expected,"gesture","wall",cmd)).kind).toBe("preview");
  t.refusePreview("  Thickness\nexceeds the inward limit. ");
  expect(await c.previewEdit(expected,"gesture","wall",{...cmd,inward_thickness:300})).toEqual({kind:"rejected",code:"invalidParameter",message:"Thickness exceeds the inward limit."});
  expect(t.sent.slice(-1)[0]?.command.type).toBe("cancel_preview");
  expect(c.canSave()).toBe(true);expect(t.edits()).toBe(0);expect(t.expected()).toBe(expected);
});
it("does not use an untrusted changed-revision refusal as a definitive message",async()=>{
  const t=previewFixture(),c=t.controller;await c.open();t.refusePreview("unsafe stale reason",42);
  const r=await c.previewEdit(t.expected(),"gesture","wall",{type:"offset_solid",body:"wall",signed_distance:-100});
  expect(r).toMatchObject({kind:"quarantined"});expect(r).not.toHaveProperty("message");expect(c.canSave()).toBe(false);
});

describe("layer-bound Box hover is an expendable targeted native read, not commit authority",()=>{
  const objectId="00000000-0000-0000-0000-000000000020",layer="00000000-0000-0000-0000-000000000010";
  const cmd={type:"document_edit",edit:{kind:"create_on_layer",edit:{object_id:objectId,layer,geometry:{type:"box",id:"wall"}}}};
  it("uses strict leased entityIds and retires before releasing projected geometry",async()=>{
    const t=previewFixture(undefined,{document_changed:true,document_upserted:[objectId]});await t.controller.open();
    expect((await t.controller.peekLayerBox(t.expected(),cmd)).kind).toBe("projection");
    const [draft,read,cancel]=t.sent.slice(2);
    expect(draft.command.edit).toEqual(cmd);expect(read.entityIds).toEqual(["wall"]);expect(read.entityId).toBeUndefined();
    expect(cancel.command).toEqual({type:"cancel_preview",lease:read.previewLease});expect(t.held()).toBe(false);expect(t.edits()).toBe(0);
    expect(await t.controller.previewEdit(t.expected(),"wall","wall",cmd)).toMatchObject({kind:"rejected"});
    expect(t.sent.length).toBe(5);
  });
  it.each([{document_changed:false,document_upserted:[objectId]},{document_changed:true,document_upserted:[]},
    {document_changed:true,document_upserted:[objectId,"extra"]},{document_changed:true,document_upserted:[objectId],document_removed:["sentinel"]}])
  ("discards mismatched authored metadata before rendering or writing (%j)",async change=>{
    const t=previewFixture(undefined,change);await t.controller.open();
    expect(await t.controller.peekLayerBox(t.expected(),cmd)).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
    expect(t.sent.slice(2).map(r=>r.command.type)).toEqual(["preview","cancel_preview"]);expect(t.edits()).toBe(0);expect(t.held()).toBe(false);
  });
});

it("peeks authored Sphere in the native body lane and retires the disposable lease before commit",async()=>{
  const objectId="00000000-0000-0000-0000-000000000020",layer="00000000-0000-0000-0000-000000000010";
  const cmd={type:"document_edit",edit:{kind:"create_on_layer",edit:{object_id:objectId,layer,geometry:{type:"sphere",id:"wall",radius:2}}}};
  const t=previewFixture(undefined,{document_changed:true,document_upserted:[objectId]});await t.controller.open();
  expect((await t.controller.peekLayerBody(t.expected(),cmd)).kind).toBe("projection");
  expect(t.sent.slice(2).map(x=>x.op)).toEqual(["execute","read","execute"]);
  expect(t.held()).toBe(false);expect(t.edits()).toBe(0);
});

it("Box draft is a passive native read and cannot hold the Store or publish a late hover",async()=>{
  const t=setup(),c=t.controller;await c.open();const lease=t.published()!,cmd={type:"box_mm",id:"b",origin_mm:[0,0,0],size_mm:[2000,2000,3000]};
  const result=await c.peekBoxDraft(lease,cmd);
  expect(result.kind).toBe("projection");expect(t.held()).toBe(false);expect(c.lockReason()).toBeUndefined();
  const late=c.peekBoxDraft(lease,cmd);expect(c.canSave()).toBe(true);expect(t.held()).toBe(false);
  const write=c.execute(lease,cmd);expect(await late).toMatchObject({kind:"rejected"});expect(await write).toMatchObject({kind:"published",revision:1});
  expect(t.sent.map(r=>r.op)).toEqual(["open","read","read","read","execute","read"]);
  expect(t.sent[2]).toMatchObject({boxDraft:cmd,expectedRevision:0});
});

 it.each(["cylinder","cone","planar_srf","loft_sections"])("%s draft stays passive and stale reply never publishes",async(type)=>{
  const t=setup(),c=t.controller;await c.open();const lease=t.published()!,cmd={type,id:"hover-body"};
  expect(await c.peekCreationDraft(lease,cmd)).toMatchObject({kind:"projection"});
  expect(t.held()).toBe(false);expect(c.lockReason()).toBeUndefined();
  const late=c.peekCreationDraft(lease,cmd);expect(c.canSave()).toBe(true);expect(t.held()).toBe(false);
  const write=c.execute(lease,cmd);expect(await late).toMatchObject({kind:"rejected"});expect(await write).toMatchObject({kind:"published",revision:1});
  expect(t.sent.map(r=>r.op)).toEqual(["open","read","read","read","execute","read"]);
  expect(t.sent[2]).toMatchObject({creationDraft:cmd,expectedRevision:0});
});
it("creation draft rejects unrelated commands without sending native request",async()=>{
  const t=setup(),c=t.controller;await c.open();const lease=t.published()!;
  for(const type of ["undo","box","sphere","extrude_sources_batch","control_edit"])
    expect(await c.peekCreationDraft(lease,{type,id:"no"})).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
  expect(t.sent.map(r=>r.op)).toEqual(["open","read"]);
});

describe("SetPt staged preview pages",()=>{
  function staged(count:number,form:"roots"|"controls"|"poles",fault?:"missing"|"duplicate"|"kind"|"history"|"graph"|"refused"|"unchanged"|"uncorrelated"){
    const ids=Array.from({length:count},(_,i)=>"member-"+i),point={x:0,y:0,z:3};
    const coords={axes:[false,false,true],world_point:point};
    const command=form==="roots"
      ?{type:"transform_batch",targets:ids.map(id=>({kind:"entity",id})),transform:{kind:"set_pt_in_frame",...coords}}
      :form==="controls"?{type:"control_edit",edits:ids.map((entity,i)=>({target:i===1?{entity,face:"real-face"}:{entity},
        action:{operation:"set_coordinates",indices:i<2?[0]:[],...coords}}))}
      :{type:"curve_edit",edits:ids.map(curve=>({curve,operation:"set_curve_control_coordinates",indices:[0],...coords}))};
    // A stationary target is absent from the native changed IDs.
    const upserted=ids.slice(1),wire={session:"native",owner:ids[0],generation:1,base_revision:0};
    const sent:any[]=[],projected:any[]=[];
    let lease:ExactAuthoringLeaseV2|undefined,page=0;
    const c=createExactAuthoringV2({
      documentId:id,chordTolerance:0.001,
      client:{async send(input){
        const q=JSON.parse(input);sent.push(q);
        const frame={protocolVersion:2,documentId:id,revision:0};
        const raw=(x:unknown)=>({kind:"reply" as const,output:JSON.stringify(x)});
        if(q.command?.type==="preview"){
          if(fault==="unchanged"||fault==="uncorrelated")return raw({
            ...(fault==="unchanged"?frame:{protocolVersion:2}),ok:false,error:{code:"previewUnchanged"}});
          return raw({...frame,ok:true,result:{op:q.op,reply:{base_revision:0,revision:0,
            output:{kind:"preview",lease:wire,change:{upserted,removed:[]}}}}});
        }
        if(q.command?.type==="cancel_preview")return raw({...frame,ok:true,result:{op:q.op,reply:{base_revision:0,revision:0,output:{kind:"preview_cancelled"}}}});
        if(q.previewLease){
          expect(q.previewLease).toEqual(wire);page++;
          const targets:string[]=q.entityIds??[q.entityId];
          const views=targets.map(entityId=>{
            const index=ids.indexOf(entityId);
            return {entityId,display:{status:"ready",kind:form==="poles"?"curve":index===1?"body":"point"}};
          });
          if(page===2){
            if(fault==="missing")views.pop();
            if(fault==="duplicate")views[0]={...views[0],entityId:upserted[0]};
            if(fault==="kind")views[0].display.kind="mesh";
            if(fault==="refused")return raw({...frame,ok:false,error:{code:"previewScopeRejected"}});
          }
          return raw({...frame,ok:true,result:{op:q.op,views,undoDepth:page===2&&fault==="history"?3:2,redoDepth:1,
            ...(page===2&&fault==="graph"?{documentGraph:{objects:[]}}:{})}});
        }
        return raw({...frame,ok:true,result:{op:q.op,views:[],undoDepth:2,redoDepth:1}});
      }},
      project:(reply,current)=>{projected.push(reply);return current;},
      publish:(_,current)=>{lease=current;return true;},
    });
    return {c,get lease(){return lease!;},sent,projected,wire,upserted,command};
  }
  it.each([["roots",513,[256,256]],["controls",258,[256,1]],["poles",258,[256,1]]] as const)
    ("reads all changed %s from one preview before projection",async(form,count,pages)=>{
      const f=staged(count,form);
      await f.c.open();
      expect(await f.c.peekM2(f.lease,f.command)).toMatchObject({kind:"projection",projection:f.lease});
      const reads=f.sent.filter(q=>q.previewLease);
      expect(reads.map(q=>q.entityIds.length)).toEqual(pages);
      expect(reads.flatMap(q=>q.entityIds)).toEqual(f.upserted);
      expect(reads.every(q=>q.expectedRevision===0)).toBe(true);
      expect(f.projected).toHaveLength(2);
      expect(f.projected[1].result.views.map((row:{entityId:string})=>row.entityId)).toEqual(f.upserted);
      expect(f.sent.filter(q=>q.command).map(q=>q.command.type)).toEqual(["preview","cancel_preview"]);
      expect(f.c.state()).toEqual({phase:"ready",revision:0});
    });
  it.each(["missing","duplicate","kind","history","graph","refused"] as const)("discards the whole preview on a %s last page",async fault=>{
    const f=staged(258,"controls",fault);await f.c.open();
    expect(await f.c.peekM2(f.lease,f.command)).toMatchObject({kind:"rejected"});
    expect(f.projected).toHaveLength(1);
    expect(f.sent.filter(q=>q.command).map(q=>q.command.type)).toEqual(["preview","cancel_preview"]);
    expect(f.c.state()).toEqual({phase:"ready",revision:0});
  });
  it("distinguishes a correlated native no-op from an uncorrelated reply",async()=>{
    for(const fault of ["unchanged","uncorrelated"] as const){
      const f=staged(258,"roots",fault);await f.c.open();
      expect(await f.c.peekM2(f.lease,f.command)).toMatchObject({kind:fault==="unchanged"?"unchanged":"rejected"});
      expect(f.sent.filter(q=>q.command).map(q=>q.command.type)).toEqual(["preview"]);
      expect(f.projected).toHaveLength(1);
      expect(f.c.state()).toEqual({phase:"ready",revision:0});
    }
  });
});
