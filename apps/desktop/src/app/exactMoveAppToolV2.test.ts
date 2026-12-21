import {describe,expect,it,vi} from "vitest";
import {computeInteractivePreview} from "../rhino/interactive";
import {DocumentStore} from "./documentStore";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {createExactMoveAppToolV2} from "./exactMoveAppToolV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState} from "../types/blueprint";
import type {MeasurementUnit} from "../core/measurement";

async function fixture(plane=WORLD_TOP_CPLANE){
  const calls:{op:string;expectedRevision?:number;command?:unknown}[]=[],store=new DocumentStore<null>("mm");
  const xyz={x:0,y:0,z:0}, placement={origin:xyz,x_axis:{...xyz,x:1},y_axis:{...xyz,y:1},normal:{...xyz,z:1}};
  let revision=0;
  const exact=createExactAppSessionV2(store,false,()=>({async send(json){
    const q=JSON.parse(json),base=revision;calls.push(q);
    if(q.op==="execute")revision++;
    const views=q.op==="read"&&revision>0?[{entityId:"body",display:{kind:"body",status:"ready",placement,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}}]:[];
    const result=q.op==="read"?{op:q.op,views,undoDepth:revision,redoDepth:0}:q.op==="execute"?
      {op:q.op,reply:{base_revision:base,revision,output:{kind:"edited"}}}:{op:q.op};
    return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision,result})};
  },dispose(){}}),()=>"doc");
  const owner=(await exact.ensure(()=>true))!;
  await owner.controller.execute(exact.current()!,{type:"box"});
  calls.length=0;
  const binding=bindKernelViewportV2(store.getKernelReadProjectionV2()!,exact.current);
  let session:InteractiveSessionState|null=null,units:MeasurementUnit="mm",cplane=structuredClone(plane);
  const body={intent:"body" as const,pick:binding.resolve(binding.view.caches[0],"face",0)!};
  let selection:typeof body|undefined=body;
  const frame=()=>({...exact.current()!,owner,cplane,viewportGeneration:1});
  const copies=vi.fn(async()=>({kind:"published" as const,revision:2}));
  const report=vi.fn();
  const tool=createExactMoveAppToolV2(()=>({
    readFrame:frame,read:()=>selection&&({binding,selection,units,frame:frame()}),
    readSession:()=>session,setSession:n=>{session=n;},observe:store.subscribe,
    execute:(lease,command)=>owner.controller.execute(lease,command),
    executeTransform:(lease,command)=>owner.controller.execute(lease,command),executeCopies:copies,report,
  }));
  const source=()=>({session:session!,frame:session!.viewportPointFrame!,generation:1});
  return {tool,source,calls,copies,store,report,select(){selection=body;},deselect(){selection=undefined;},get session(){return session;},changeUnits(){units="m";},
    changePlane(){cplane={...cplane,origin:[0,0,1]};},reselect(){selection={...body};}};
}

describe("exact Move point tool",()=>{
  it("requires the current viewport receipt at both points and executes exactly one Rust transport mutation",async()=>{
    const f=await fixture();
    f.tool.start();
    expect(f.session?.selectedTargetIds).toEqual([]);
    const old=f.source();
    await f.tool.point([0,0,0],undefined);
    await f.tool.point([0,0,0],{...old,generation:3});
    expect(f.session?.stepIndex).toBe(0);
    await f.tool.point([1,2,3],old);
    expect(f.session?.stepIndex).toBe(1);
    await f.tool.point([3,2,1],old);
    expect(f.calls).toEqual([]);
    const ghost=computeInteractivePreview(f.session!,[3,2,1],[]);
    expect(ghost.meshes[0]?.positions).toEqual([[2,0,-2],[3,0,-2],[2,1,-2]]);
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
    const target=f.source();
    await Promise.all([f.tool.point([3,2,1],target),f.tool.point([3,2,1],target)]);
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"move",body:"body",world_displacement:{x:2,y:0,z:-2}}});
    expect(f.session).toBeNull();
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
    expect(f.report).toHaveBeenLastCalledWith("result","Exact Move complete.");
  });
  it("retiring units, CPlane, selection, or Escape after the first point sends no mutation",async()=>{
    for(const change of ["changeUnits","changePlane","reselect","cancel"] as const){
      const f=await fixture();
      f.tool.start();
      await f.tool.point([1,2,3],f.source());
      const old=f.source();
      if(change==="cancel")f.tool.cancel();else f[change]();
      f.tool.reconcile();
      expect(f.session).toBeNull();
      await f.tool.point([4,4,4],old);
      expect(f.calls).toEqual([]);
    }
  });
});


describe("leased Rhino transforms",()=>{
  it.each(["point","length","factor"])("Scale1D keeps its base/reference axis and stretches only along it by %s",async mode=>{
    const f=await fixture();
    f.tool.start("Scale1D");
    await f.tool.point([0,0,0],f.source());
    if(mode==="factor"){
      expect(f.tool.text("2",[1,0,0])).toBe(true);
      expect(f.calls).toEqual([]);
    }
    await f.tool.point([1,0,0],f.source());
    if(mode!=="factor"){
      const ghost=computeInteractivePreview(f.session!,[0,2,0],[]);
      expect(ghost.meshes[0]?.positions).toEqual([[0,0,0],[2,0,0],[0,1,0]]);
      expect(f.calls).toEqual([]);
      if(mode==="point")await f.tool.point([0,2,0],f.source());
      else f.tool.text("2000",[1,0,0]);
    }
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"scale_1d",body:"body",axis:"x",factor:2}});
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
  });

  it("uses the captured construction plane normal for both Rotate ghost and native request",async()=>{
    const f=await fixture(WORLD_FRONT_CPLANE);
    f.tool.start("Rotate");
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([1,0,0],f.source());
    const ghost=computeInteractivePreview(f.session!,[0,0,1],[]);
    const point=ghost.meshes[0]?.positions[1];
    expect(point?.[0]).toBeCloseTo(0,12);
    expect(point?.[1]).toBeCloseTo(0,12);
    expect(point?.[2]).toBeCloseTo(1,12);
    expect(f.calls).toEqual([]);
    await f.tool.point([0,0,1],f.source());
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"rotate",body:"body",world_axis:{x:0,y:-1,z:0},radians:Math.PI/2}});
  });

  it("rejects a noncardinal native mirror rather than applying the render-only ghost",async()=>{
    const f=await fixture();
    f.tool.start("Mirror");
    await f.tool.point([0,0,0],f.source());
    expect(computeInteractivePreview(f.session!,[1,1,0],[]).meshes).toHaveLength(1);
    await f.tool.point([1,1,0],f.source());
    expect(f.calls).toEqual([]);
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
    expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("not supported"));
    f.tool.cancel();
    expect(f.session).toBeNull();
  });
});


it("postselection waits for Enter, then typed world and relative Move points submit one exact displacement",async()=>{
  const f=await fixture();
  f.deselect();
  f.tool.start();
  expect(f.session?.options.__selecting).toBe("Yes");
  f.select();
  expect(f.session?.options.__selecting).toBe("Yes");
  expect(f.tool.text("",[0,0,0])).toBe(true);
  expect(f.session?.prompt).toBe("Point to move from:");
  f.tool.text("w3,2,1",[0,0,0]);
  await vi.waitFor(()=>expect(f.session?.pickedPoints).toEqual([[3,2,1]]));
  f.tool.text("r0,3,0",[0,0,0]);
  await vi.waitFor(()=>expect(f.session).toBeNull());
  expect(f.calls).toHaveLength(2);
  expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"move",world_displacement:{x:0,y:3,z:0}}});
});

it("shows each staged exact Copy, sends one atomic batch on Enter, and none on Escape",async()=>{
  const f=await fixture();
  const picks=async()=>{
    f.tool.start("Copy");
    await f.tool.point([1,2,0],f.source());
    await f.tool.point([3,2,0],f.source());
    await f.tool.point([1,5,0],f.source());
    const preview=computeInteractivePreview(f.session!,[1,7,0],[]);
    expect(preview.meshes.map(m=>m.positions[0])).toEqual([[0,5,0],[2,0,0],[0,3,0]]);
    expect(f.copies).not.toHaveBeenCalled();
  };
  await picks();f.tool.cancel();
  expect(f.session).toBeNull();expect(f.copies).not.toHaveBeenCalled();
  await picks();f.tool.text("",[1,7,0]);f.tool.text("",[1,7,0]);
  await vi.waitFor(()=>expect(f.session).toBeNull());
  expect(f.copies).toHaveBeenCalledTimes(1);
  expect(f.copies).toHaveBeenCalledWith({documentId:"doc",revision:1},"body",[[2,0,0],[0,3,0]]);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
});
