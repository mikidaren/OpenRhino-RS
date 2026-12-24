import {describe,expect,it} from "vitest";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {OffsetEdit} from "./orderedExactEditV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";

const documentId="model-incarnation";
const origin={x:0,y:0,z:0}, x_axis={x:1,y:0,z:0}, y_axis={x:0,y:1,z:0}, normal={x:0,y:0,z:1};
const placement={origin,x_axis,y_axis,normal};
const outputs=(count:number)=>Array.from({length:count},(_,i)=>({id:"draft-"+i,kind:i%2===0?"body":"curve"} as const));
const row=({id,kind}:ReturnType<typeof outputs>[number])=>({entityId:id,display:kind==="body"?
  {kind,status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
    indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}:
  {kind,status:"ready",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}});
const array={type:"array_batch"};
function fixture(count:number, fault?:"missing"|"unavailable"|"graph"|"wrongKind"|"deleted"|"badCommit",pair=false,sideReply?:(q:any)=>unknown){
  const expected=pair?[1,2].map(i=>({id:"pair:"+i,kind:"curve" as const})):outputs(count), sent:any[]=[];
  let revision=0,generation=0,lease:ExactAuthoringLeaseV2|undefined,published=0,selectionVersion=0;
  const change={upserted:expected.map(o=>o.id),removed:fault==="deleted"?["other"]:[],
    ...(fault==="graph"?{document_changed:true,document_upserted:["instance"]}:{})};
  const controller=createExactAuthoringV2({documentId,chordTolerance:.001,project:projectKernelReadReplyV2,
    publish(_view,current){lease=current;published++;return true;},
    client:{async send(input){
      const q=JSON.parse(input);sent.push(q);
      const reply=(result:unknown)=>({kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,documentId,revision,result})} as const);
      const base_revision=revision;
      if(q.op==="open")return reply({op:"open"});
      if(q.op==="query_offset_preview_side")return reply(sideReply?.(q)??{op:q.op,source:q.source,pick:q.pick,previewLease:q.previewLease,side:"same"});
      if(q.op==="read"){
        let views=q.previewLease?[...expected].reverse().map(row):[];
        if(q.previewLease&&fault==="missing")views.pop();
        if(q.previewLease&&fault==="wrongKind")views[0]=row({...expected[expected.length-1],kind:expected[expected.length-1].kind==="body"?"curve":"body"});
        if(q.previewLease&&fault==="unavailable")return reply({op:"read",undoDepth:0,redoDepth:0,
          views:[...views.slice(1),{entityId:views[0].entityId,display:{kind:"body",status:"unavailable",code:"test"}}]});
        return reply({op:"read",undoDepth:revision,redoDepth:0,views});
      }
      let output:unknown;
      if(q.command.type==="preview")output={kind:"preview",change,lease:{session:"native",owner:q.command.owner,generation:++generation,base_revision}};
      if(q.command.type==="cancel_preview")output={kind:"preview_cancelled"};
      if(q.command.type==="commit_preview"){revision++;output={kind:"edited",change:fault==="badCommit"?{...change,upserted:[]}:change};}
      if(!output)throw Error("Unexpected wire call");
      return reply({op:"execute",reply:{revision,base_revision,output}});
    }},
  });
  return {controller,expected,sent,current:()=>lease!,published:()=>published,stillCurrent:()=>selectionVersion===0,
    changeSelection:()=>{selectionVersion++;}};
}

describe("native exact preview outputs",()=>{
  it.each([7,256])("reads the %i native outputs as one detached projection and waits for a complete paint acknowledgement",async count=>{
    const t=fixture(count),c=t.controller;await c.open();
    const before=t.current(),p=await c.previewOutputs(before,"array-owner",t.expected,array,t.stillCurrent);
    if(p.kind!=="preview")throw Error("expected native batch preview");
    expect(t.sent[t.sent.length-1]).toMatchObject({op:"read",entityIds:t.expected.map(o=>o.id),previewLease:{generation:1}});
    expect(t.published()).toBe(1);
    expect(p.projection.caches.length+(p.projection.curveCaches?.length??0)).toBe(count);
    expect(c.canSave()).toBe(false);
    const ids=t.expected.map(o=>o.id);
    expect(c.markPreviewOutputsRendered(before,{...p.lease},ids,p.projection)).toBe(false);
    expect(c.markPreviewOutputsRendered(before,p.lease,ids,{...p.projection})).toBe(false);
    expect(c.markPreviewOutputsRendered(before,p.lease,ids.slice(1),p.projection)).toBe(false);
    expect(c.markPreviewOutputsRendered(before,p.lease,[...ids.slice(1),ids[1]],p.projection)).toBe(false);
    expect(await c.commitPreviewOutputs(before,p.lease)).toEqual({kind:"rejected",code:"previewNotRendered"});
    expect(c.markPreviewOutputsRendered(before,p.lease,ids.reverse(),p.projection)).toBe(true);
    expect(await c.commitPreviewOutputs(before,p.lease)).toEqual({kind:"published",revision:1});
    expect(t.sent.filter(q=>q.command?.type==="commit_preview")).toHaveLength(1);
    expect(t.published()).toBe(2);
  });
  it.each(["missing","unavailable","graph","wrongKind","deleted"] as const)("fails closed on native %s output",async fault=>{
    const t=fixture(7,fault),c=t.controller;await c.open();
    expect(await c.previewOutputs(t.current(),"array-owner",t.expected,array,t.stillCurrent)).toEqual({kind:"rejected",
      code:fault==="graph"||fault==="deleted"?"invalidPreviewTarget":"invalidPreviewDisplay"});
    expect(t.sent[t.sent.length-1]?.command.type).toBe("cancel_preview");
    expect(c.canSave()).toBe(true);
    expect(t.published()).toBe(1);
  });
  it("ignores a superseded output acknowledgement before commit",async()=>{
    const t=fixture(7),c=t.controller;await c.open();
    const before=t.current(),a=await c.previewOutputs(before,"owner",t.expected,array,t.stillCurrent);
    const b=await c.previewOutputs(before,"owner",t.expected,array,t.stillCurrent);
    if(a.kind!=="preview"||b.kind!=="preview")throw Error("expected two preview generations");
    expect(c.markPreviewOutputsRendered(before,a.lease,t.expected.map(o=>o.id),a.projection)).toBe(false);
    expect(await c.commitPreviewOutputs(before,b.lease)).toEqual({kind:"rejected",code:"previewNotRendered"});
    expect(await c.cancelPreviewOutputs(before,b.lease)).toEqual({kind:"unchanged",revision:0});
  });
  it("cancels rather than commits a painted batch when host authority becomes stale at the same kernel revision",async()=>{
    const t=fixture(7),c=t.controller;await c.open();
    const before=t.current(),p=await c.previewOutputs(before,"owner",t.expected,array,t.stillCurrent);
    if(p.kind!=="preview")throw Error("expected native preview");
    expect(c.markPreviewOutputsRendered(before,p.lease,t.expected.map(o=>o.id),p.projection)).toBe(true);
    t.changeSelection();
    expect(await c.commitPreviewOutputs(before,p.lease)).toEqual({kind:"rejected",code:"stalePreviewAuthority"});
    expect(t.sent[t.sent.length-1]?.command.type).toBe("cancel_preview");
    expect(t.published()).toBe(1);
    expect(c.canSave()).toBe(true);
  });
  it("quarantines if a native commit reports a different geometry set than the fully painted draft",async()=>{
    const t=fixture(7,"badCommit"),c=t.controller;await c.open();
    const before=t.current(),p=await c.previewOutputs(before,"owner",t.expected,array,t.stillCurrent);
    if(p.kind!=="preview")throw Error("expected native preview");
    expect(c.markPreviewOutputsRendered(before,p.lease,t.expected.map(o=>o.id),p.projection)).toBe(true);
    expect(await c.commitPreviewOutputs(before,p.lease)).toEqual({kind:"quarantined",write:"committed",revision:1});
    expect(t.published()).toBe(1);
  });
});

it.each([undefined,"graph","missing","wrongKind","deleted"] as const)("pair transport retains the real lease, with strict two-ID validation (%s)",async fault=>{
  const cmd:OffsetEdit={type:"curve_edit",edits:[{operation:"offset_picked",curve:"rail",pick:[4,3],distance:2,both_sides:true,chart:placement,output_prefix:"pair"}]};
  const t=fixture(2,fault,true);await t.controller.open();const l=t.current();
  expect(await t.controller.peekOffsetCurve(l,cmd)).toMatchObject({kind:"rejected",code:"pairPreviewRequired"});
  const r=await t.controller.prepareOffsetPair(l,cmd,t.stillCurrent);
  if(fault){expect(r.kind).toBe("rejected");expect(t.sent[t.sent.length-1]?.command.type).toBe("cancel_preview");}
  else{
    if(r.kind!=="pair")throw Error("expected native pair");
    expect(r.projection.curveCaches?.map(x=>x.entityId).sort()).toEqual(["pair:1","pair:2"]);
    expect(t.sent.find(q=>q.previewLease)?.entityIds).toEqual(["pair:1","pair:2"]);
    expect(t.controller.canSave()).toBe(false);expect(r.mark(["pair:1"])).toBe(false);
    expect(await r.commit()).toMatchObject({kind:"rejected",code:"previewNotRendered"});
    expect(r.mark(["pair:2","pair:1"])).toBe(true);expect(await r.cancel()).toMatchObject({kind:"unchanged"});
  }
  expect(t.controller.canSave()).toBe(true);expect(t.published()).toBe(1);
});

it.each(["intact","source","pick","lease","side"] as const)("binds side proof to the actual source, pick and generation: %s",async fault=>{
  const cmd:OffsetEdit={type:"curve_edit",edits:[{operation:"offset_picked",curve:"rail",pick:[1,3],distance:2,both_sides:true,chart:placement,output_prefix:"pair"}]};
  const t=fixture(2,undefined,true,q=>({op:q.op,source:fault==="source"?"other":q.source,
    pick:fault==="pick"?[2,99]:q.pick,previewLease:fault==="lease"?{...q.previewLease,generation:88}:q.previewLease,side:fault==="side"?"almost":"same"}));
  await t.controller.open();const r=await t.controller.prepareOffsetPair(t.current(),cmd,t.stillCurrent);if(r.kind!=="pair")throw Error("missing pair");
  expect(await r.side([2,3])).toBe(fault==="intact"?"same":"unknown");expect(t.published()).toBe(1);
  t.changeSelection();expect(await r.side([2,3])).toBe("unknown");expect(t.sent.filter(q=>q.op==="query_offset_preview_side")).toHaveLength(1);
  await r.cancel();expect(t.controller.canSave()).toBe(true);
});
