import {describe,it,expect} from "vitest";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";

const documentId="union-doc", operands=["a","b","c"];
const origin={x:0,y:0,z:0},x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
const row={entityId:"a",display:{kind:"body",status:"ready",placement:{origin,x_axis,y_axis,normal},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}};
const change={upserted:["a"],removed:["b","c"]};

function fixture(draftChange:unknown=change,commitChange:unknown=change){
  const sent:any[]=[];
  let revision=0,lease:ExactAuthoringLeaseV2|undefined,published=0,current=true;
  const c=createExactAuthoringV2({documentId,chordTolerance:.001,project:projectKernelReadReplyV2,
    publish(_v,next){published++;lease=next;return true;},
    client:{async send(input){
      const q=JSON.parse(input);sent.push(q);
      const reply=(result:unknown)=>({kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,documentId,revision,result})} as const);
      if(q.op==="open")return reply({op:"open"});
      if(q.op==="read")return reply({op:"read",undoDepth:revision,redoDepth:0,views:q.previewLease?[row]:[]});
      const base_revision=revision;
      let output:unknown;
      if(q.command.type==="preview")output={kind:"preview",change:draftChange,lease:{session:"native",owner:q.command.owner,generation:1,base_revision}};
      if(q.command.type==="cancel_preview")output={kind:"preview_cancelled"};
      if(q.command.type==="commit_preview"){revision++;output={kind:"edited",change:commitChange};}
      if(!output)throw Error("Unexpected wire call");
      return reply({op:"execute",reply:{revision,base_revision,output}});
    }},
  });
  return {c,sent,lease:()=>lease!,published:()=>published,stillCurrent:()=>current,expire(){current=false;}};
}
describe("connected union replacement preview (host contract)",()=>{
  it("requires a survivor draw and an exact live mask of all original operands",async()=>{
    const f=fixture(),c=f.c;await c.open();const l=f.lease();
    const p=await c.previewUnionReplacement(l,"union",operands,f.stillCurrent);
    if(p.kind!=="preview")throw Error("expected replacement draft");
    expect(f.sent.find(q=>q.command?.type==="preview")?.command.edit).toEqual({type:"boolean_many",operation:"union",operands});
    expect(f.sent[f.sent.length-1]).toMatchObject({op:"read",entityIds:["a"],previewLease:{generation:1}});
    expect(c.canSave()).toBe(false);
    expect(f.published()).toBe(1);
    // The old additive acknowledgement is never authority for replacement.
    expect(c.markPreviewOutputsRendered(l,p.lease,["a"],p.projection)).toBe(false);
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected",code:"previewNotRendered"});
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],["b","c"],p.projection,()=>true)).toBe(false);
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],["a","b","b"],p.projection,()=>true)).toBe(false);
    expect(c.markPreviewUnionReplacementRendered(l,{...p.lease},["a"],operands,p.projection,()=>true)).toBe(false);
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],operands,{...p.projection},()=>true)).toBe(false);
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,[],operands,p.projection,()=>true)).toBe(false);
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],operands,p.projection,()=>false)).toBe(false);
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],operands,p.projection,()=>true)).toBe(true);
    expect(await c.commitPreviewOutputs(l,p.lease)).toMatchObject({kind:"rejected"});
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"published",revision:1});
    expect(f.sent.filter(q=>q.command?.type==="commit_preview")).toHaveLength(1);
  });
  it.each([
    {upserted:["a"],removed:["b"]},{upserted:["a"],removed:["b","b"]},
    {upserted:["a","b"],removed:["b","c"]},{upserted:["a"],removed:["b","c","foreign"]},
    {...change,document_changed:true},{...change,document_removed:["instance"]},
  ])("cancels malformed native replacement changeset %o",async bad=>{
    const f=fixture(bad);await f.c.open();
    expect(await f.c.previewUnionReplacement(f.lease(),"union",operands,f.stillCurrent)).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
    expect(f.sent[f.sent.length-1]?.command.type).toBe("cancel_preview");
    expect(f.published()).toBe(1);
  });
  it("rejects missing, duplicate, or excessive operands before native RPC",async()=>{
    const f=fixture();await f.c.open();const before=f.sent.length;
    for(const bad of [["a","b"],["a","b","a"],["a","b"," "],["a",,"c"] as string[],Array.from({length:17},(_,i)=>String(i))]){
      expect(await f.c.previewUnionReplacement(f.lease(),"union",bad,f.stillCurrent)).toMatchObject({kind:"rejected"});
    }
    expect(f.sent).toHaveLength(before);
  });
  it("retires a painted draft if the original residents become unmasked at commit",async()=>{
    const f=fixture(),c=f.c;await c.open();const l=f.lease();
    const p=await c.previewUnionReplacement(l,"union",operands,f.stillCurrent);
    if(p.kind!=="preview")throw Error("expected replacement");
    let masked=true;
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],operands,p.projection,()=>masked)).toBe(true);
    masked=false;
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected",code:"stalePreviewAuthority"});
    expect(f.sent[f.sent.length-1]?.command.type).toBe("cancel_preview");
    expect(f.sent.filter(q=>q.command?.type==="commit_preview")).toHaveLength(0);
  });
  it("cancels without writing when host selection expires at same native revision",async()=>{
    const f=fixture(),c=f.c;await c.open();const l=f.lease();
    const p=await c.previewUnionReplacement(l,"union",operands,f.stillCurrent);
    if(p.kind!=="preview")throw Error("expected replacement");
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],operands,p.projection,()=>true)).toBe(true);
    f.expire();
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected",code:"stalePreviewAuthority"});
    expect(f.sent[f.sent.length-1]?.command.type).toBe("cancel_preview");
    expect(f.published()).toBe(1);
  });
  it("cancels a live replacement using the normal retirement path",async()=>{
    const f=fixture(),c=f.c;await c.open();const l=f.lease();
    const p=await c.previewUnionReplacement(l,"union",operands,f.stillCurrent);
    if(p.kind!=="preview")throw Error("expected replacement");
    expect(await c.cancelPreviewOutputs(l,p.lease)).toEqual({kind:"unchanged",revision:0});
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected"});
    expect(f.published()).toBe(1);
    expect(c.canSave()).toBe(true);
  });
  it("quarantines an allegedly committed result with a different removed set",async()=>{
    const f=fixture(change,{...change,removed:["b","other"]}),c=f.c;await c.open();const l=f.lease();
    const p=await c.previewUnionReplacement(l,"union",operands,f.stillCurrent);
    if(p.kind!=="preview")throw Error("expected replacement");
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,["a"],operands,p.projection,()=>true)).toBe(true);
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"quarantined",write:"committed",revision:1});
    expect(f.published()).toBe(1);
  });
});
