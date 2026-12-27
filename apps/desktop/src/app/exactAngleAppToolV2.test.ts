import {describe,expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import type {CPlanePt} from "../viewport/cplane";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {createExactAngleAppToolV2,type ExactAngleToolPortsV2} from "./exactAngleAppToolV2";

function fixture(impl:ExactAngleToolPortsV2["measure"]=async()=>135){
  let session:InteractiveSessionState|null=null,owner={},documentId="angle-doc",
      revision=5,viewportGeneration=2,cplane=structuredClone(WORLD_TOP_CPLANE),busy=false;
  const measure=vi.fn(impl),report=vi.fn();
  const tool=createExactAngleAppToolV2(()=>({
    read:()=>busy?undefined:{frame:{owner,documentId,revision,viewportGeneration,cplane}},
    readSession:()=>session,setSession:next=>{session=next;},observe:()=>()=>{},measure,report,measureDistance:async()=>0.6,units:()=>"mm",
  }));
  const hit=()=>({session:session!,frame:session!.viewportPointFrame!,generation:viewportGeneration});
  const revoke={
    owner:()=>{owner={};},document:()=>{documentId="other";},revision:()=>{revision++;},
    viewport:()=>{viewportGeneration++;},plane:()=>{cplane=structuredClone(WORLD_TOP_CPLANE);},
    mutatePlane:()=>{cplane.origin[0]++;},escape:()=>tool.cancel(),
    replace:()=>{session={...session!,prompt:"Other command"};},
  };
  return {tool,hit,measure,report,revoke,markBusy:(v:boolean)=>{busy=v;},
    get session(){return session;}};
}
const points:CPlanePt[]=[[0,0,0],[1,0,0],[10,0,0],[10,1,0]];
async function firstThree(f:ReturnType<typeof fixture>){
  f.tool.start();
  for (const p of points.slice(0,3))await f.tool.point(p,f.hit());
}

describe("exact Angle viewport points",()=>{
  it("requires four current branded points and reports only the returned Rust degree value",async()=>{
    const f=fixture();
    f.tool.start();
    expect(f.session?.commandName).toBe("Angle");
    expect(f.session?.viewportPointFrame?.anyPane).toBe(true);
    expect(f.session?.viewportPointFrame?.basePlane).toBe(f.session?.viewportPointFrame?.plane);
    const first=f.hit(),a:CPlanePt=[...points[0]];
    await f.tool.point(a);
    await f.tool.point(a,{...first,generation:3});
    await f.tool.point(a,{...first,frame:{...first.frame}});
    await f.tool.point([Infinity,0,0],first);
    expect(f.session?.stepIndex).toBe(0);
    await f.tool.point(a,first);
    a[0]=99;
    await f.tool.point(points[1],first); // previous stage ticket
    expect(f.session?.pickedPoints).toEqual([[0,0,0]]);
    await f.tool.point(points[1],f.hit());
    await f.tool.point(points[2],f.hit());
    expect(f.measure).not.toHaveBeenCalled();
    const last=f.hit();
    await Promise.all([f.tool.point(points[3],last),f.tool.point(points[3],last)]);
    expect(f.measure).toHaveBeenCalledTimes(1);
    expect(f.measure).toHaveBeenCalledWith({documentId:"angle-doc",revision:5},{
      kind:"angle",from1:{x:0,y:0,z:0},to1:{x:1,y:0,z:0},from2:{x:10,y:0,z:0},to2:{x:10,y:1,z:0},
    },expect.any(AbortSignal));
    // Real point angle is 90°. Report the stubbed 135° verbatim, proving no local math.
    expect(f.report).toHaveBeenLastCalledWith("result","Exact Angle: 135°.");
    expect(f.session).toBeNull();
  });
  it("rejects a coincident leg endpoint in its own step but allows a repeated shared vertex",async()=>{
    const f=fixture();f.tool.start();
    await f.tool.point([0,0,0],f.hit());
    await f.tool.point([0,0,0],f.hit());
    expect(f.session?.stepIndex).toBe(1);
    expect(f.report).toHaveBeenLastCalledWith("info","Angle: choose a different finite endpoint for this leg.");
    await f.tool.point([1,0,0],f.hit());
    await f.tool.point([0,0,0],f.hit());
    await f.tool.point([0,0,0],f.hit());
    expect(f.session?.stepIndex).toBe(3);expect(f.measure).not.toHaveBeenCalled();
    await f.tool.point([0,0,1],f.hit());
    expect(f.measure).toHaveBeenCalledTimes(1);
    expect(f.measure).toHaveBeenCalledWith({documentId:"angle-doc",revision:5},
      {kind:"angle",from1:{x:0,y:0,z:0},to1:{x:1,y:0,z:0},from2:{x:0,y:0,z:0},to2:{x:0,y:0,z:1}},expect.any(AbortSignal));
  });
  it.each(["owner","document","revision","viewport","plane","mutatePlane","escape","replace"] as const)
    ("never queries stale picks after %s changes",async key=>{
      const f=fixture();
      await firstThree(f);
      const before=f.hit();
      f.revoke[key]();
      await f.tool.point(points[3],before);
      f.tool.reconcile();
      expect(f.measure).not.toHaveBeenCalled();
      if(key==="replace")expect(f.session?.prompt).toBe("Other command");
      else expect(f.session).toBeNull();
    });
  it.each(["escape","replace","revision"] as const)("suppresses a late result after %s",async key=>{
    let resolve!:(n:number)=>void;
    const f=fixture(()=>new Promise(r=>{resolve=r;}));
    await firstThree(f);
    const pending=f.tool.point(points[3],f.hit());
    f.markBusy(true);
    f.tool.reconcile();
    expect(f.session).not.toBeNull();
    f.revoke[key]();
    f.tool.reconcile();
    const signal=f.measure.mock.calls[0][2];
    expect(signal.aborted).toBe(key!=="revision");
    f.markBusy(false);
    resolve(90);
    await pending;
    expect(f.report.mock.calls.some(([level])=>level==="result")).toBe(false);
    if(key==="replace")expect(f.session?.prompt).toBe("Other command");
    else expect(f.session).toBeNull();
  });
  it.each([undefined,NaN,-1,181])("reports a read failure without retrying: %s",async value=>{
    const f=fixture(async()=>value);
    await firstThree(f);
    await f.tool.point(points[3],f.hit());
    expect(f.measure).toHaveBeenCalledTimes(1);
    expect(f.session).toBeNull();
    expect(f.report).toHaveBeenLastCalledWith("error","Angle: Rust could not measure the supplied points.");
  });
});

it("Distance uses two real viewport points and native metres in document units",async()=>{
  const f=fixture(); f.tool.start("Distance");
  await f.tool.point([0,0,0],f.hit()); expect(f.session?.stepIndex).toBe(1);
  await f.tool.point([0.6,0,0],f.hit());
  expect(f.report).toHaveBeenLastCalledWith("result","Exact Distance: 600 mm");
  expect(f.session).toBeNull();
});
