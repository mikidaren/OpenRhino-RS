import {describe,expect,it,vi} from "vitest";
import {DocumentStore} from "./documentStore";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {createExactMoveAppToolV2} from "./exactMoveAppToolV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState} from "../types/blueprint";
import type {MeasurementUnit} from "../core/measurement";

async function fixture(){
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
  let session:InteractiveSessionState|null=null,units:MeasurementUnit="mm",cplane=structuredClone(WORLD_TOP_CPLANE);
  let selection={intent:"body" as const,pick:binding.resolve(binding.view.caches[0],"face",0)!};
  const report=vi.fn();
  const tool=createExactMoveAppToolV2(()=>({
    read:()=>({binding,selection,units,frame:{...exact.current()!,owner,cplane,viewportGeneration:1}}),
    readSession:()=>session,setSession:n=>{session=n;},observe:store.subscribe,
    execute:(lease,command)=>owner.controller.execute(lease,command),report,
  }));
  const source=()=>({session:session!,frame:session!.viewportPointFrame!,generation:1});
  return {tool,source,calls,store,report,get session(){return session;},changeUnits(){units="m";},
    changePlane(){cplane={...cplane,origin:[0,0,1]};},reselect(){selection={...selection};}};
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
