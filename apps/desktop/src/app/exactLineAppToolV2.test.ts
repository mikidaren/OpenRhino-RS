import {describe,expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import type {MeasurementUnit} from "../core/measurement";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {createExactLineAppToolV2,createExactLineStartGateV2,type ExactLineToolPortsV2} from "./exactLineAppToolV2";

function fixture(submit:ExactLineToolPortsV2["execute"]=async()=>({kind:"published",revision:6})){
  let session:InteractiveSessionState|null=null,owner={},documentId="exact-doc",
      revision=5,viewportGeneration=2,units:MeasurementUnit="mm",cplane=structuredClone(WORLD_TOP_CPLANE);
  const execute=vi.fn(submit),report=vi.fn();
  const tool=createExactLineAppToolV2(()=>({
    read:()=>({frame:{owner,documentId,revision,viewportGeneration,cplane},units}),
    readSession:()=>session,setSession:next=>{session=next;},observe:()=>()=>{},id:()=>"line-id",execute,report,
  }));
  const hit=()=>({session:session!,frame:session!.viewportPointFrame!,generation:viewportGeneration});
  const revoke={
    owner:()=>{owner={};},document:()=>{documentId="other";},revision:()=>{revision++;},
    viewport:()=>{viewportGeneration++;},units:()=>{units="m";},
    plane:()=>{cplane=structuredClone(WORLD_TOP_CPLANE);},inPlacePlane:()=>{cplane.origin[0]++;},
    escape:()=>tool.cancel(),replace:()=>{session={...session!,prompt:"Other command"};},
  };
  return {tool,hit,execute,report,revoke,get session(){return session;}};
}

describe("SketchUp exact pencil",()=>{
  it("keeps successive strokes in the double-clicked occurrence and exits to the model",async()=>{
    let session:InteractiveSessionState|null=null,revision=0;
    const owner={},execute=vi.fn(async()=>({kind:"published" as const,revision:++revision}));
    const tool=createExactLineAppToolV2(()=>({
      read:()=>({frame:{owner,documentId:"doc",revision,viewportGeneration:1,cplane:WORLD_TOP_CPLANE},units:"mm"}),
      readSession:()=>session,setSession:s=>{session=s;},id:()=>"s"+revision,execute,report:vi.fn(),observe:()=>()=>{},
    }));
    tool.start(undefined,true,[],"linked");
    await session!.exactPencilDrag?.([0,0,0],[1,0,0]);
    expect(session!.pencilInstance).toBe("linked");
    expect(tool.candidate([1,1,0])).toBeUndefined();
    session!.exactDocumentText?.("1m,1m,0");
    await Promise.resolve();
    expect(execute).toHaveBeenCalledTimes(2);
    expect(execute).toHaveBeenLastCalledWith({documentId:"doc",revision:1},expect.objectContaining({type:"super_line"}),undefined,"linked");
    tool.cancel();
    tool.start(undefined,true);
    expect(session!.pencilInstance).toBeUndefined();
  });
  it("resizes the latest loose stroke until the cursor indicates a new direction",async()=>{
    let session:InteractiveSessionState|null=null,revision=0;
    let cursor:[number,number,number]=[2,0,0];
    const owner={},execute=vi.fn(async()=>({kind:"published" as const,revision:++revision}));
    const tool=createExactLineAppToolV2(()=>({
      read:()=>({frame:{owner,documentId:"doc",revision,viewportGeneration:1,cplane:WORLD_TOP_CPLANE},units:"mm"}),
      readSession:()=>session,setSession:s=>{session=s;},id:()=>"s"+revision,execute,report:vi.fn(),observe:()=>()=>{},hover:()=>cursor,
    }));
    tool.start(undefined,true);
    await session!.exactPencilDrag?.([0,0,0],cursor);
    session!.exactDocumentText?.("3000");
    await Promise.resolve();
    expect(execute).toHaveBeenLastCalledWith({documentId:"doc",revision:1},{type:"resize_super_line",previous:"s0",id:"s1",start:{x:0,y:0,z:0},end:{x:3,y:0,z:0}},undefined);
    cursor=[3,5,0];
    session!.exactDocumentText?.("2m");
    await Promise.resolve();
    expect(execute).toHaveBeenLastCalledWith({documentId:"doc",revision:2},{type:"super_line",id:"s2",start:{x:3,y:0,z:0},end:{x:3,y:2,z:0}},undefined);
  });
  it("accepts a delayed viewport step only in its original continuous pencil run",async()=>{
    let session:InteractiveSessionState|null=null,revision=0;
    const owner={},execute=vi.fn(async()=>({kind:"published" as const,revision:++revision}));
    const tool=createExactLineAppToolV2(()=>({
      read:()=>({frame:{owner,documentId:"doc",revision,viewportGeneration:1,cplane:WORLD_TOP_CPLANE},units:"mm"}),
      readSession:()=>session,setSession:s=>{session=s;},id:()=>"s"+revision,execute,report:vi.fn(),observe:()=>()=>{},
    }));
    tool.start(undefined,true);
    const source=()=>({session:session!,frame:session!.viewportPointFrame!,generation:1});
    await tool.point([0,0,0],source());
    const lagging=source();
    await tool.point([1,0,0],lagging);
    const pending=tool.point([2,0,0],lagging);
    await tool.point([3,0,0],lagging);
    await pending;
    expect(revision).toBe(3);
    session!.exactPencilReset!();
    await tool.point([4,0,0],lagging);
    expect(session!.pickedPoints).toEqual([]);
  });
  it("commits consecutive strokes against new revisions and restarts after closure",async()=>{
    let session:InteractiveSessionState|null=null,revision=0;
    const owner={},execute=vi.fn(async()=>({kind:"published" as const,revision:++revision}));
    const tool=createExactLineAppToolV2(()=>({
      read:()=>({frame:{owner,documentId:"doc",revision,viewportGeneration:1,cplane:WORLD_TOP_CPLANE},units:"mm"}),
      readSession:()=>session,setSession:s=>{session=s;},id:()=>"s"+revision,execute,report:vi.fn(),observe:()=>()=>{},
    }));
    const click=(x:number,y:number)=>tool.point([x,y,0],{session:session!,frame:session!.viewportPointFrame!,generation:1});
    tool.start(undefined,true);
    await click(0,0);
    const first=click(2,0);
    await click(1,1);
    await first;
    await click(0,0);
    expect(execute).toHaveBeenCalledTimes(3);
    expect(execute).toHaveBeenNthCalledWith(2,{documentId:"doc",revision:1},{type:"super_line",id:"s1",start:{x:2,y:0,z:0},end:{x:1,y:1,z:0}},undefined);
    expect(session!.pickedPoints).toEqual([]);
    await session!.exactPencilDrag?.([8,9,0],[10,10,0]);
    expect(session!.pickedPoints).toEqual([[10,10,0]]);
    expect(session!.exactPencilReset?.()).toBe(true);
    expect(session!.pickedPoints).toEqual([]);
    expect(session!.exactPencilReset?.()).toBe(false);
    tool.cancel();
    expect(session).toBeNull();
  });
});

describe("exact Line viewport points",()=>{
  it("rejects unbranded, stale and wrong-generation points, then makes exactly one SI write",async()=>{
    const f=fixture();
    f.tool.start();
    expect(f.session?.commandName).toBe("Line");
    const first=f.hit();
    await f.tool.point([1,2,3]);
    await f.tool.point([1,2,3],{...first,generation:3});
    expect(f.session?.stepIndex).toBe(0);
    const a:[number,number,number]=[1,2,3];
    await f.tool.point(a,first);
    a[0]=99;
    expect(f.session?.pickedPoints).toEqual([[1,2,3]]);
    await f.tool.point([4,5,6],first);
    expect(f.execute).not.toHaveBeenCalled();
    const second=f.hit();
    await f.tool.point([1,2,3],second);
    expect(f.session?.stepIndex).toBe(1);
    await Promise.all([f.tool.point([4,5,6],second),f.tool.point([4,5,6],second)]);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith({documentId:"exact-doc",revision:5},
      {type:"line",id:"line-id",start:{x:1,y:2,z:3},end:{x:4,y:5,z:6}});
    expect(f.session).toBeNull();
    expect(f.report).toHaveBeenLastCalledWith("result","Exact Line complete.");
  });
  it("arms an any-pane frame and accepts genuine typed world/relative coordinates in project units",async()=>{
    const f=fixture();
    f.tool.start();
    expect(f.session?.viewportPointFrame?.anyPane).toBe(true);
    const firstText=f.session?.exactDocumentText;
    expect(firstText?.("r1,2,3")).toBe(true);
    expect(f.session?.stepIndex).toBe(0);
    expect(firstText?.("w1000,2000,3000")).toBe(true);
    expect(f.session?.pickedPoints).toEqual([[1,2,3]]);
    expect(firstText?.("w9,9,9")).toBe(true); // old stage cannot authorize the endpoint
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.session?.exactDocumentText?.("500mm")).toBe(true); // an unproven hover direction cannot be used
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.session?.exactDocumentText?.("r500mm,0,2m")).toBe(true);
    await Promise.resolve();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith({documentId:"exact-doc",revision:5},
      {type:"line",id:"line-id",start:{x:1,y:2,z:3},end:{x:1.5,y:2,z:5}});
  });
  it("can mix a physical start and typed end but never write after the authority is revoked",async()=>{
    const f=fixture();f.tool.start();await f.tool.point([1,2,3],f.hit());
    const text=f.session?.exactDocumentText;
    expect(text?.("w1000,2000,3000")).toBe(true); // coincident
    expect(text?.("w1,2,NaN")).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    f.revoke.revision();
    expect(text?.("w2000,2000,3000")).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();expect(f.session).toBeNull();
  });
  it.each(["owner","document","revision","viewport","units","plane","inPlacePlane","escape","replace"] as const)
    ("does not write after %s changes between picks",async key=>{
      const f=fixture();
      f.tool.start();
      await f.tool.point([1,2,3],f.hit());
      const before=f.hit(),text=f.session?.exactDocumentText;
      f.revoke[key]();
      expect(text?.("w4m,5m,6m")).toBe(true);
      await f.tool.point([4,5,6],before);
      f.tool.reconcile();
      expect(f.execute).not.toHaveBeenCalled();
      if(key==="replace")expect(f.session?.prompt).toBe("Other command");
      else expect(f.session).toBeNull();
    });
  it("does not report success on a quarantined commit",async()=>{
    const f=fixture(async()=>({kind:"quarantined",write:"unknown",revision:5}));
    f.tool.start();
    await f.tool.point([1,2,3],f.hit());
    await f.tool.point([4,5,6],f.hit());
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.report).toHaveBeenLastCalledWith("error","Line: kernel result could not be confirmed.");
    expect(f.session).toBeNull();
  });
});


describe("exact Line bootstrap cancellation",()=>{
  it("Escape or a later request revokes a delayed start without suppressing the replacement",async()=>{
    const gate=createExactLineStartGateV2(),arm=vi.fn();
    let release!:()=>void;
    const ready=new Promise<void>(resolve=>{release=resolve;});
    const pending=(current:()=>boolean,name:string)=>ready.then(()=>{if(current())arm(name);});
    const escaped=pending(gate.request(),"escaped");gate.reset();
    const replaced=pending(gate.request(),"old");
    const live=pending(gate.request(),"new");
    release();await Promise.all([escaped,replaced,live]);
    expect(arm.mock.calls).toEqual([["new"]]);
  });
});

it("cuts only the release level on a ring drag, without a stray next anchor",async()=>{
  const f=fixture(async()=>({kind:"published",revision:5}));
  f.tool.start(undefined,true);
  f.session!.exactDocumentText?.("环切");
  await f.session!.exactPencilDrag?.([5.4,0,3.5],[5.4,0,3.6]);
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute.mock.calls[0][1]).toMatchObject({type:"super_line_ring",point:{x:5.4,y:0,z:3.6}});
  expect(f.session!.pickedPoints).toEqual([]);
  expect(f.session!.pencilSurfaceMode).toBeUndefined();
});
it.each([["投影",true],["贴面",false]] as const)("uses the surface command for %s",async(label,project)=>{
  const f=fixture(async()=>({kind:"published",revision:5}));
  f.tool.start(undefined,true);
  f.session!.exactDocumentText?.(label);
  await f.session!.exactPencilDrag?.([0,0,4],[6,3.6,4]);
  expect(f.execute.mock.calls[0][1]).toMatchObject({type:"super_line_trace",project});
  expect(f.session!.pencilSurfaceMode).toBeUndefined();
});
it.each(["分面","SplitFace"] as const)("uses the surface command for %s",async(label)=>{
  const f=fixture(async()=>({kind:"published",revision:5}));
  f.tool.start(undefined,true);
  f.session!.exactDocumentText?.(label);
  await f.session!.exactPencilDrag?.([0,0,4],[6,3.6,4]);
  expect(f.execute.mock.calls[0][1]).toMatchObject({type:"super_line_split"});
  expect(f.session!.pencilSurfaceMode).toBeUndefined();
});

it("uses two picks for direction before committing a single projected stroke",async()=>{
  const f=fixture(async()=>({kind:"published",revision:5}));
  f.tool.start(undefined,true);
  f.session!.exactDocumentText?.("Direction");
  await f.session!.exactPencilDrag?.([2,3,4],[3,5,1]);
  expect(f.execute).not.toHaveBeenCalled();
  await f.session!.exactPencilDrag?.([0,0,4],[6,3.6,4]);
  expect(f.execute.mock.calls[0][1]).toMatchObject({type:"super_line_project",direction:{x:1,y:2,z:-3}});
  expect(f.session!.pencilSurfaceMode).toBeUndefined();
});

it("cuts directly with two direction picks before committing a single projected stroke",async()=>{
  const f=fixture(async()=>({kind:"published",revision:5}));
  f.tool.start(undefined,true);
  f.session!.exactDocumentText?.("SlopeSplit");
  await f.session!.exactPencilDrag?.([2,3,4],[3,5,1]);
  expect(f.execute).not.toHaveBeenCalled();
  await f.session!.exactPencilDrag?.([0,0,4],[6,3.6,4]);
  expect(f.execute.mock.calls[0][1]).toMatchObject({type:"super_line_project",split:true,direction:{x:1,y:2,z:-3}});
  expect(f.session!.pencilSurfaceMode).toBeUndefined();
});

it.each(["SlopeSplit","Direction"])("resets %s after direction picks without exiting the pencil",async label=>{
  const f=fixture();
  f.tool.start(undefined,true);
  f.session!.exactDocumentText?.(label);
  await f.session!.exactPencilDrag?.([2,3,4],[3,5,1]);
  expect(f.session!.pencilDirectionReady).toBe(true);
  expect(f.session!.exactPencilReset?.()).toBe(true);
  expect(f.session!.pencilSurfaceMode).toBeUndefined();
  expect(f.session!.pencilDirectionReady).toBe(false);
  expect(f.session!.exactPencilReset?.()).toBe(false);
  expect(f.execute).not.toHaveBeenCalled();
  await f.session!.exactPencilDrag?.([0,0,0],[1,0,0]);
  expect(f.execute.mock.calls[0][1]).toMatchObject({type:"super_line"});
});
