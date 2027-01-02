import {describe, expect, it, vi} from "vitest";
import type {Mesh} from "three";
import {KernelReadDisplay} from "../viewport/kernelReadDisplay";
import {createExactAuthoringV2} from "./exactAuthoringV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {
  kernelReadProjectionSupportsDeltaV2,
  projectKernelReadDeltaV2,
  projectKernelReadReplyV2,
  type KernelReadProjectionV2,
} from "./kernelReadProjectionV2";

const documentId="model/incarnation", lease=(revision:number)=>({documentId,revision});
const frame=(revision:number,result:object)=>({protocolVersion:2,ok:true,...lease(revision),result});
const read=(revision:number,views:unknown[],extra:object={})=>
  frame(revision,{op:"read",undoDepth:revision,redoDepth:0,views,...extra});
const patch=(baseRevision:number,removedEntityIds:unknown[],extra:object={})=>
  ({baseRevision,removedEntityIds,...extra});
const placement={origin:{x:10,y:2,z:3},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body=(entityId:string)=>({entityId,display:{kind:"body",status:"ready",placement,
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]}});
const line=(entityId:string,length=1)=>({entityId,display:{kind:"curve",status:"ready",representation:"line",
  placement,positions:[[0,0,0],[length,0,0]]}});
const unavailable=(entityId:string)=>({entityId,display:{kind:"curve",status:"unavailable",code:"curveDisplayUnsupported"}});
const graph=(entityId:string)=>({
  status:"ready",unitSystem:4,metresPerUnit:0.001,sourceOmissions:[],groups:[],materials:[],definitions:[],
  instances:[],definitionViews:[],
  layers:[{id:"layer",name:"Layer",parent:null,material:null,color:[0,0,0,255],plot_color:[0,0,0,255],
    plot_weight_mm:0,visible:true,locked:false,expanded:false}],
  objects:[{id:"obj",name:"Object",owner:{kind:"model"},mode:"normal",layer:"layer",material:null,
    material_source:"layer",entityId}],
});

describe("incremental committed Rust projection",()=>{
  it("keeps 1,000 unchanged body/curve buffers, merges removals and upserts, and mints only current picks",()=>{
    const bodyRows=Array.from({length:1000},(_,i)=>body(`body-${String(i).padStart(4,"0")}`));
    const before=projectKernelReadReplyV2(read(10,[...bodyRows,line("curve-keep"),unavailable("curve-edit"),line("curve-drop")],
      {supportsDelta:true,documentGraph:graph("body-0000")}),lease(10))!;
    let live=lease(10);
    const oldTools=bindKernelViewportV2(before,()=>live);
    const cachedBody=before.caches[0];
    const oldPick=oldTools.resolve(cachedBody,"face",0)!;
    const changed=line("curve-edit",7);
    const after=projectKernelReadDeltaV2(read(11,[changed,line("curve-new")],patch(10,["curve-drop","ephemeral"])),lease(11),before)!;
    live=lease(11);
    expect(after.caches).toBe(before.caches);
    expect(after.curveCaches?.find(c=>c.entityId==="curve-keep")).toBe(before.curveCaches![0]);
    expect(after.curveCaches?.map(c=>c.entityId).sort()).toEqual(["curve-edit","curve-keep","curve-new"]);
    expect(after.documentGraph).toBe(before.documentGraph);
    expect(after.unavailable).toEqual([]);
    expect(after.curveCaches?.find(c=>c.entityId==="curve-edit")?.positions[1]).toEqual([7,0,0]);
    changed.display.positions[1][0]=200;
    expect(after.curveCaches?.find(c=>c.entityId==="curve-edit")?.positions[1]).toEqual([7,0,0]);
    const newTools=bindKernelViewportV2(after,()=>live);
    expect(oldTools.faceEditSelection([oldPick])).toBeUndefined();
    expect(newTools.faceEditSelection([oldPick])).toBeUndefined();
    expect(newTools.resolve(cachedBody,"face",0)).toMatchObject({revision:11,id:"face"});
    expect(kernelReadProjectionSupportsDeltaV2(after)).toBe(true);
  });

  it("retains an unchanged graph-owned point while applying exact point upserts and removals",()=>{
    const point=(entityId:string,x:number)=>({entityId,display:{kind:"point",status:"ready",point:{x,y:2,z:3}}});
    const before=projectKernelReadReplyV2(read(2,[point("owned",1),point("old",7),body("body")],
      {supportsDelta:true,documentGraph:graph("owned")}),lease(2))!;
    const after=projectKernelReadDeltaV2(read(3,[point("new",9)],patch(2,["old"])),lease(3),before)!;
    expect(after.pointCaches).toEqual([{entityId:"new",point:{x:9,y:2,z:3}},before.pointCaches?.[0]]);
    expect(after.pointCaches?.[1]).toBe(before.pointCaches?.[0]);
    expect(after.documentGraph).toBe(before.documentGraph);
    expect(after.caches).toBe(before.caches);
    expect(projectKernelReadDeltaV2(read(4,[],patch(3,["owned"])),lease(4),after)).toBeUndefined();
  });

  it("rebuilds only an edited Three.js body and does not dispose the other 99",()=>{
    const bodies=Array.from({length:100},(_,i)=>body(`body-${String(i).padStart(3,"0")}`));
    const before=projectKernelReadReplyV2(read(1,bodies,{supportsDelta:true}),lease(1))!;
    const renderer=new KernelReadDisplay();
    try {
      renderer.sync(undefined,before);
      const roots=[...renderer.group.children];
      const disposed=roots.map(root=>{
        const callback=vi.fn();
        (root.children[0] as Mesh).geometry.addEventListener("dispose",callback);
        return callback;
      });
      const updated=body("body-005");
      updated.display.positions[1][0]=3;
      const after=projectKernelReadDeltaV2(read(2,[updated],patch(1,[])),lease(2),before)!;
      renderer.sync(undefined,after);
      expect(renderer.group.children).toHaveLength(100);
      expect(disposed[5]).toHaveBeenCalledTimes(1);
      expect(roots[5].parent).toBeNull();
      for(let i=0;i<100;i++)if(i!==5){
        expect(after.caches[i]).toBe(before.caches[i]);
        expect(roots[i].parent).toBe(renderer.group);
        expect(disposed[i]).not.toHaveBeenCalled();
      }
    } finally {renderer.dispose();}
  });

  it("distinguishes explicit graph replacement/removal from an unchanged graph",()=>{
    const before=projectKernelReadReplyV2(read(2,[body("a"),body("b")],{supportsDelta:true,documentGraph:graph("a")}),lease(2))!;
    const replaced=projectKernelReadDeltaV2(read(3,[],patch(2,["a"],{documentGraph:graph("b")})),lease(3),before)!;
    expect(replaced.documentGraph).not.toBe(before.documentGraph);
    expect(replaced.caches).toEqual([before.caches[1]]);
    const removed=projectKernelReadDeltaV2(read(4,[],patch(3,[],{documentGraph:null})),lease(4),replaced)!;
    expect(removed.documentGraph).toBeUndefined();
    expect(removed.caches).toBe(replaced.caches);
  });

  it("rejects ambiguous deltas, mismatched revisions/incarnations, and invalid graph links",()=>{
    const before=projectKernelReadReplyV2(read(2,[body("a"),body("b")],{supportsDelta:true,documentGraph:graph("a")}),lease(2))!;
    const valid=read(3,[body("b")],patch(2,[]));
    expect(projectKernelReadReplyV2(valid,lease(3))).toBeUndefined();
    expect(projectKernelReadDeltaV2(valid,{...lease(3),documentId:"other"},before)).toBeUndefined();
    expect(projectKernelReadDeltaV2(read(2,[body("b")],patch(2,[])),lease(2),before)).toBeUndefined();
    for(const invalid of [
      read(3,[body("b")],patch(1,[])),read(3,[body("b")],patch(2,["b"])),
      read(3,[],patch(2,["b","b"])),read(3,[body("b"),line("b")],patch(2,[])),
      read(3,[{...body("b"),display:{}}],patch(2,[])),
      read(3,[],patch(2,["a"])),read(3,[],patch(2,[],{documentGraph:{status:"ready"}})),
      read(3,[],patch(2,[],{documentGraph:graph("not-present")})),read(3,[],{baseRevision:2}),
    ]) expect(projectKernelReadDeltaV2(invalid,lease(3),before)).toBeUndefined();
    expect(projectKernelReadDeltaV2(read(2,[],patch(2,[])),lease(2),before)).toBe(before);
  });
});

function session(mode:"new"|"old"|"malformed",initialRevision=0,inline=true) {
  let revision=initialRevision, published:KernelReadProjectionV2|undefined;
  let fallback=false;
  const sent:Record<string,unknown>[]=[];
  const controller=createExactAuthoringV2({
    documentId,chordTolerance:0.001,
    client:{send:async(input:string)=>{
      const q=JSON.parse(input);sent.push(q);
      let response:unknown;
      if(q.op==="open")response=frame(0,{op:"open"});
      else if(q.op==="execute"){
        const previous=revision++;
        const delta=inline&&q.deltaChordTolerance?{op:"read",undoDepth:revision,redoDepth:0,views:[line("first",revision+1)],
          ...patch(mode==="malformed"?previous+1:previous,[])}:undefined;
        response=frame(revision,{op:"execute",reply:{base_revision:previous,revision},delta});
      }
      else if(q.baseRevision!==undefined&&!fallback)response=read(revision,revision===q.baseRevision?[]:[line("first",revision+1)],
        patch(mode==="malformed"?q.baseRevision+1:q.baseRevision,[]));
      else response=read(revision,[line("first",revision+1),body("second")],mode==="old"?{}:{supportsDelta:true});
      return {kind:"reply",output:JSON.stringify(response)};
    }},
    project:projectKernelReadReplyV2,
    deltaRead:{canUseBase:kernelReadProjectionSupportsDeltaV2,project:projectKernelReadDeltaV2},
    publish:(value)=>{published=value;return true;},
  });
  return {controller,sent,published:()=>published,fallback:()=>{fallback=true;}};
}

describe("authoring full/delta read negotiation",()=>{
  it.each(["line","polyline","circle","box","sphere","cylinder","planar_srf"])("publishes created %s from one native execute and authenticated delta",async type=>{
    const {controller:c,sent,published}=session("new");
    await c.open();
    const before=published()!;
    expect(await c.execute(lease(0),{type})).toMatchObject({kind:"published",revision:1});
    expect(sent.slice(2)).toMatchObject([{op:"execute",expectedRevision:0,deltaChordTolerance:0.001}]);
    expect(published()?.caches[0]).toBe(before.caches[0]);
    expect(published()?.curveCaches?.[0].positions[1][0]).toBe(2);
  });
  it("publishes a SubD primitive inline without applying the fast path to native mesh edits",async()=>{
    const {controller:c,sent}=session("new");
    await c.open();
    expect(await c.execute(lease(0),{type:"extra_subd_op",op:{op:"box"}})).toMatchObject({kind:"published",revision:1});
    expect(sent.slice(2)).toMatchObject([{op:"execute",expectedRevision:0,deltaChordTolerance:0.001}]);
    expect(await c.execute(lease(1),{type:"extra_subd_op",op:{op:"offset"}})).toMatchObject({kind:"published",revision:2});
    expect(sent.slice(3).map(r=>r.op)).toEqual(["execute","read"]);
    expect(sent[3]).not.toHaveProperty("deltaChordTolerance");
  });

  it("publishes a pencil delta in one round trip and checks its base",async()=>{
    for(const mode of ["new","malformed"] as const){
      const {controller:c,sent,published}=session(mode);
      await c.open();
      const before=published();
      const result=await c.execute(lease(0),{type:"super_line"});
      expect(sent.slice(2)).toMatchObject([{op:"execute",expectedRevision:0,deltaChordTolerance:0.001}]);
      expect(result.kind).toBe(mode==="new"?"published":"quarantined");
      expect(published()===before).toBe(mode==="malformed");
    }
  });

  it("uses the last published revision for deltas, and processes authoritative full fallback in one read",async()=>{
    const {controller:c,sent,published,fallback}=session("new",0,false);
    expect(await c.open()).toMatchObject({kind:"published",revision:0});
    expect(sent[1]).toEqual({protocolVersion:2,documentId,op:"read",expectedRevision:0,chordTolerance:0.001});
    const before=published()!;
    expect(await c.execute(lease(0),{type:"line"})).toMatchObject({kind:"published",revision:1});
    expect(sent[3]).toMatchObject({op:"read",expectedRevision:1,baseRevision:0,baseChordTolerance:0.001});
    expect(published()?.caches[0]).toBe(before.caches[0]);
    expect(await c.refresh(lease(1))).toMatchObject({kind:"unchanged",revision:1});
    expect(sent[4]).toMatchObject({op:"read",expectedRevision:1,baseRevision:1});
    fallback();
    expect(await c.execute(lease(1),{type:"line"})).toMatchObject({kind:"published",revision:2});
    expect(sent.slice(5).map(q=>q.op)).toEqual(["execute","read"]);
    expect(published()?.curveCaches?.[0].positions[1][0]).toBe(3);
  });

  it("uses an adopted committed projection as the base without a duplicate cold read",async()=>{
    const {controller:c,sent}=session("new",12,false);
    const projection=projectKernelReadReplyV2(read(12,[body("second")],{supportsDelta:true}),lease(12))!;
    expect(await c.stageOpen(async()=>({...lease(12),projection,current:()=>true,retire:async()=>{} }),()=>true))
      .toMatchObject({kind:"published",revision:12});
    expect(await c.execute(lease(12),{type:"line"})).toMatchObject({kind:"published",revision:13});
    expect(sent).toMatchObject([
      {op:"execute",expectedRevision:12},
      {op:"read",expectedRevision:13,baseRevision:12,baseChordTolerance:0.001},
    ]);
  });

  it("never sends incremental fields to a pre-delta Rust host",async()=>{
    const {controller:c,sent}=session("old");
    await c.open();
    expect(await c.execute(lease(0),{type:"line"})).toMatchObject({kind:"published",revision:1});
    expect(sent[3]).not.toHaveProperty("baseRevision");
    expect(sent[3]).not.toHaveProperty("baseChordTolerance");
  });

  it("quarantines a malformed delta after a committed write without retrying or replacing the live projection",async()=>{
    const {controller:c,sent,published}=session("malformed");
    await c.open();
    const before=published();
    expect(await c.execute(lease(0),{type:"line"})).toEqual({kind:"quarantined",write:"committed",revision:1});
    expect(published()).toBe(before);
    expect(sent.map(q=>q.op)).toEqual(["open","read","execute"]);
  });
});
