import { describe, expect, it } from "vitest";
import { DocumentStore } from "../app/documentStore";
import { exactSaveBlockedByOwnerV2, createExactAppSessionV2, executeExactAppCommandV2, prepareExactAppEditV2, runExactAppPrimitiveV2 } from "../app/exactAppSessionV2";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
// @ts-expect-error -- Vite ?raw import
import source from "../App.tsx?raw";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
function harness(){
  const store=new DocumentStore<null>("m"), calls:{op:string;command?:unknown;expectedRevision?:number}[]=[];
  let revision=0,disposed=false;
  const session=createExactAppSessionV2(store,false,()=>({async send(input){
    const q=JSON.parse(input); calls.push(q);
    const start=revision;
    if(q.op==="execute"&&q.command?.type!=="export_step")revision++;
    const views=revision ? [{entityId:"body-a",display:{kind:"body",status:"ready",placement,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face-a"],edgeSegmentIds:["edge-a"]}}] : [];
    const result=q.op==="read"?{op:q.op,undoDepth:revision,redoDepth:0,views}:q.op==="execute"
      ?{op:q.op,reply:{base_revision:start,revision,output:q.command?.type==="export_step"
        ?{kind:"step",text:"ISO-10303-21;\nEND-ISO-10303-21;"}:{kind:"edited"}}}:{op:q.op};
    return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision,result})};
  },dispose(){disposed=true;}}),()=>"app-doc");
  return {session,store,calls,disposed:()=>disposed};
}

describe("single-owner App v2 routing",()=>{
  it("routes toolbar/command/picker to one exact entry, not the retired v1 authoring route",()=>{
    expect(source).toContain('const runPrimaryBox=useCallback(()=>{void runCommand("Box")');
    expect(source).toContain("if(isExactPrimitiveV2(name))return runExactPrimitiveV2(");
    expect(source).not.toContain("runSessionBox");
    expect(source.indexOf("if (outcome.exactPrimitiveV2)")).toBeLessThan(source.indexOf("if (outcome.acceptCellSelection"));
    expect(source).toContain("kernelViewportV2={viewV2}");
    expect(source.split(/\r?\n/).length).toBeLessThanOrEqual(12750);
  });
  it("clears exact and old transient selections reciprocally",()=>{
    const picked=source.split('picked:(pick:KernelDisplayPickV2,')[1]!.split("log(")[0]!;
    expect(picked).toContain("handleClearSubObject();selectedMeshIdsRef.current=[];selectedCurveIdsRef.current=[];");
    expect(source.split("const releaseComponentPick")[1]!.split("const handleSelectMeshes")[0]).toContain("selectionV2.current ||");
    expect(source).toContain('if(locked&&name==="SelNone"){handleClearSubObject();');
  });
  it("does not bootstrap an ordinary document candidate",async()=>{
    const {session,calls}=harness();
    expect(await session.ensure(()=>false)).toBeUndefined();
    expect(calls).toEqual([]);
  });
  it("writes an explicit Box once using metres and Rust revision ownership",async()=>{
    const {session,calls,store}=harness(),reported:string[]=[];
    await runExactAppPrimitiveV2({name:"Box",raw:"Width=1000mm Depth=2m Height=3m",units:"m",
      plane:WORLD_TOP_CPLANE,argsOnly:true,pickAllowed:true,canStart:()=>true,valid:()=>true,eligible:()=>true,
      operation:session,id:()=>"body-a",arm(){throw Error("unexpected picker");},report:r=>reported.push(r)});
    expect(calls.map(q=>q.op)).toEqual(["open","read","execute","read"]);
    expect(calls[2]).toMatchObject({expectedRevision:0, command:{type:"box",id:"body-a",width:1,depth:2,height:3}});
    expect(store.getKernelReadProjectionV2()?.caches.map(body=>body.bodyId)).toEqual(["body-a"]);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(session.locked()).toBe(true);
    expect(reported).toEqual(["published"]);
  });
  it("accepts body or face only from a current minted receipt and honors explicit Rotate axis",async()=>{
    const {session,store}=harness(),owner=await session.ensure(()=>true),lease=session.current()!;
    await owner!.controller.execute(lease,{type:"box"});
    const view=store.getKernelReadProjectionV2()!,binding=bindKernelViewportV2(view,session.current);
    const pick=binding.resolve(view.caches[0],"face",0)!;
    expect(prepareExactAppEditV2("Rotate","Angle=90 Axis=1,0,0","m",binding,{pick,intent:"body"}))
      .toMatchObject({expectedRevision:1,command:{type:"rotate",body:"body-a",world_axis:{x:1,y:0,z:0},radians:Math.PI/2}});
    expect(prepareExactAppEditV2("Move","1,2,3","m",binding,{pick:{...pick},intent:"body"})).toBeUndefined();
    expect(prepareExactAppEditV2("PushPull","250mm","m",binding,{pick,intent:"subObject"}))
      .toMatchObject({expectedRevision:1,command:{type:"push_pull",target:{body:"body-a",face:"face-a"},signed_distance:.25}});
    await owner!.controller.execute(session.current()!,{type:"move"});
    expect(prepareExactAppEditV2("PushPull","1m","m",binding,{pick,intent:"subObject"})).toBeUndefined();
  });
  it("executes supported Rhino transforms via the live lease and refuses unrepresentable edits without dispatch",async()=>{
    const {session,store,calls}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const dispatch=async(name:string,raw:string)=>{
      const view=store.getKernelReadProjectionV2()!,binding=bindKernelViewportV2(view,session.current);
      const pick=binding.resolve(view.caches[0],"face",0)!;
      return executeExactAppCommandV2(session,()=>true,name,raw,"mm",binding,{pick,intent:"body"},"fixture",()=>{},undefined,()=>"copy-b");
    };
    for (const [name, raw, type] of [
      ["Rotate3D","Angle=35 Center=0,0,0 Axis=1,2,3","rotate"],
      ["Scale","Factor=2 Center=0,0,0","scale_3d"],
      ["Scale1D","Factor=2 Center=0,0,0 Axis=0,1,0","scale_1d"],
      ["Scale2D","Factor=2 Center=0,0,0","scale_2d"],
      ["ScaleNU","Factors=1,2,3 Center=0,0,0","scale_3d"],
      ["Scale3D","Factors=1,2,3 Center=0,0,0","scale_3d"],
      ["Mirror","Point=0,0,0 Normal=0,1,0","mirror"],
      ["Copy","Delta=0,0,0","copy"],
    ]) {
      const revision=session.current()!.revision, before=calls.length;
      expect(await dispatch(name,raw)).toBe(true);
      expect(calls[before]).toMatchObject({op:"execute",expectedRevision:revision,command:{type,body:"body-a"}});
      expect(session.current()!.revision).toBe(revision+1);
    }
    const before=calls.length,revision=session.current()!.revision;
    expect(await dispatch("Copy","Delta=10mm,0,0")).toBe(true);
    expect(await dispatch("Mirror","Point=0,0,0 Normal=1,1,0")).toBe(true);
    expect(await dispatch("Scale1D","")).toBe(true);
    expect(calls).toHaveLength(before);
    expect(session.current()!.revision).toBe(revision);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(source).toContain('isExactAppTypedTransformV2(parsed.spec.name)');
    expect(source).toContain('Scale3D(?=\\s|$)/i,"$1ScaleNU"');
  });
  it("queries STEP at the exact lease without committing or publishing new geometry",async()=>{
    const {session,store,calls}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const before=store.getKernelReadProjectionV2();
    const step=await owner!.controller.queryStep(session.current()!,"body-a","ap242");
    expect(step).toMatchObject({kind:"step",revision:1,text:expect.stringMatching(/^ISO-10303-21;/)});
    expect(calls.map(q=>q.op)).toEqual(["open","read","execute","read","execute"]);
    expect(store.getKernelReadProjectionV2()).toBe(before);
  });
});


describe("App Save ownership",()=>{
  it("a live v2 document can save without a legacy v1 session",async()=>{
    const {session}=harness();
    const owner=await session.ensure(()=>true);
    expect(owner).toBeDefined();
    const lease=session.current()!;
    expect((await owner!.controller.execute(lease,{type:"box"})).kind).toBe("published");
    expect(session.locked()).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,false,false)).toBe(false);
    expect(exactSaveBlockedByOwnerV2(session,true,false,true)).toBe(true);
    expect(source).toContain("if(exactSaveBlockedByOwnerV2(exactV2,rustProjectLocked(),");
  });
  it("preserves the legacy v1 archive readiness and gesture guard",()=>{
    const {session}=harness();
    expect(exactSaveBlockedByOwnerV2(session,true,false,false)).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,true,true)).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,true,false)).toBe(false);
    expect(exactSaveBlockedByOwnerV2(session,false,false,false)).toBe(false);
  });
});
