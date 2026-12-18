import {describe, expect, it} from "vitest";
import {createKernelSessionV2Client} from "../api/kernelSessionV2";
import {createExactAuthoringV2} from "../app/exactAuthoringV2";
import {isExactJsonCommandDraft, normalizePastedCommandText, sanitizeCommandLine} from "../rhino/commandInputSanitize";
import {commandPhysicalText} from "../rhino/commandPhysicalKeys";

const frame={origin:[10,20,30],xAxis:[0,1,0],yAxis:[0,0,1],normal:[1,0,0]};
const profile={bodyId:"半圆屋面",frame,
  outer:[{type:"line",start:[-4,0],end:[4,0]},{type:"arc",center:[0,0],radius:4,startAngle:0,sweepAngle:Math.PI}],
  holes:[[{type:"arc",center:[0,1],radius:0.5,startAngle:0,sweepAngle:-2*Math.PI}]]};
const documentId="open-sheet-document";
const lease0={documentId,revision:0},lease1={documentId,revision:1};

function fixture(outcome: "ready"|"rustRejected"|"wrongReceipt"|"noEdit"|"readUnavailable" = "ready") {
  let revision=0,current=lease0,ownsHold=false;
  const requests:Array<Record<string,unknown>>=[], published:number[]=[];
  let holds=0,releases=0;
  const client=createKernelSessionV2Client({native:true,invokeNative:async (command,{request})=>{
    const input=JSON.parse(request);
    expect(command).toBe("kernel_session_command_v2");
    requests.push(input);
    expect(input.documentId).toBe(documentId);
    const envelope=(result:unknown)=>JSON.stringify({protocolVersion:2,ok:true,documentId,revision,result});
    if(input.op==="open")return envelope({op:"open"});
    expect(input.expectedRevision).toBe(revision);
    if(input.op==="read") {
      if(revision>0&&outcome==="readUnavailable") throw Error("read unavailable");
      return envelope({op:"read",views:[]});
    }
    if(input.op!=="planar_srf")throw Error("unexpected opcode");
    if(outcome==="rustRejected")return JSON.stringify({protocolVersion:2,ok:false,documentId,revision,error:{code:"profileRejected"}});
    if(outcome==="noEdit")return envelope({op:"planar_srf",reply:{base_revision:revision,revision}});
    const base_revision=revision++;
    return envelope({op:outcome==="wrongReceipt"?"loft_sections":"planar_srf",reply:{base_revision,revision}});
  }});
  const controller=createExactAuthoringV2({documentId,chordTolerance:0.001,client,
    project:(_reply,lease)=>lease.revision,
    publish:(projection,lease)=>{published.push(projection);current=lease;return true;},
    leaseOwner:{current:()=>current,holdAuthoring:()=>{if(ownsHold)return false;ownsHold=true;holds++;return true;},
      releaseAuthoring:()=>{ownsHold=false;releases++;}}});
  return {client,controller,requests,published, held:()=>ownsHold, counts:()=>[holds,releases]};
}

describe("scoped PlanarSrf command input and owned exact transport",()=>{
  it("preserves exact PlanarSrf JSON without broadening ordinary Rhino macro input",()=>{
    const literal=' _PlanarSrf '+JSON.stringify(profile);
    expect(isExactJsonCommandDraft(literal)).toBe(true);
    expect(sanitizeCommandLine(literal)).toBe(literal);
    expect(JSON.parse(normalizePastedCommandText("PlanarSrf "+JSON.stringify(profile,null,2)).slice(10))).toEqual(profile);
    expect(commandPhysicalText({key:"Process",code:"BracketLeft",shiftKey:true},"PlanarSrf ")).toBe("{");
    expect(isExactJsonCommandDraft("PlanarSrfTest {}")).toBe(false);
    expect(sanitizeCommandLine("Line [1,2]")).toBe("Line 1,2");
    expect(sanitizeCommandLine("PlanarSrf")).toBe("PlanarSrf");
    const trailing=literal+";Delete";
    expect(sanitizeCommandLine(trailing)).toBe(trailing);
    expect(()=>JSON.parse(trailing.trim().slice(11))).toThrow();
  });

  it("submits one strict Rust profile under the current lease and publishes only the next committed read",async()=>{
    const h=fixture();
    expect(await h.controller.open()).toEqual({kind:"published",revision:0});
    expect(await h.controller.planarSrf(lease0,profile)).toEqual({kind:"published",revision:1});
    expect(h.requests.map(x=>x.op)).toEqual(["open","read","planar_srf","read"]);
    expect(h.requests[2]).toEqual({protocolVersion:2,op:"planar_srf",documentId,expectedRevision:0,profile});
    expect(h.published).toEqual([0,1]);
    expect(h.counts()).toEqual([1,1]);
    expect(h.held()).toBe(false);
    await expect(h.controller.planarSrf(lease0,profile)).resolves.toEqual({kind:"rejected",code:"staleRevision"});
    expect(h.requests).toHaveLength(4);
    expect(h.controller.canSave()).toBe(true);
  });

  it("rejects nonliteral fields before acquiring a Store hold, while Rust rejects genuine invalid geometry",async()=>{
    const h=fixture("rustRejected");
    await h.controller.open();
    for(const unsafe of [{...profile,displacement:[0,0,0]},{...profile,frame:{...frame,extra:1}},
      {...profile,outer:[{type:"polyline",points:[[0,0],[1,1]]}]}]) {
      expect(await h.controller.planarSrf(lease0,unsafe)).toMatchObject({kind:"rejected"});
    }
    expect(h.requests).toHaveLength(2);
    expect(h.counts()).toEqual([0,0]);
    const geometricallyOpen={...profile,outer:profile.outer.slice(0,1),holes:[]};
    expect(await h.controller.planarSrf(lease0,geometricallyOpen)).toEqual({kind:"rejected",code:"profileRejected"});
    expect(h.requests.map(x=>x.op)).toEqual(["open","read","planar_srf"]);
    expect(h.published).toEqual([0]);
    expect(h.counts()).toEqual([1,1]);
    expect(h.controller.canSave()).toBe(true);
  });

  it("quarantines a cross-op receipt and an acknowledged edit with unpublishable read",async()=>{
    const wrong=fixture("wrongReceipt");
    await wrong.controller.open();
    expect(await wrong.controller.planarSrf(lease0,profile)).toEqual({kind:"quarantined",write:"unknown",revision:0});
    expect(wrong.published).toEqual([0]);
    expect(wrong.controller.canSave()).toBe(false);
    const uncommitted=fixture("noEdit");
    await uncommitted.controller.open();
    expect(await uncommitted.controller.planarSrf(lease0,profile)).toEqual({kind:"quarantined",write:"unknown",revision:0});
    expect(uncommitted.published).toEqual([0]);
    const missing=fixture("readUnavailable");
    await missing.controller.open();
    expect(await missing.controller.planarSrf(lease0,profile)).toEqual({kind:"quarantined",write:"committed",revision:1});
    expect(missing.published).toEqual([0]);
    expect(missing.controller.canSave()).toBe(false);
    expect(await missing.controller.planarSrf(lease1,profile)).toMatchObject({kind:"rejected",code:"quarantined"});
  });
});
