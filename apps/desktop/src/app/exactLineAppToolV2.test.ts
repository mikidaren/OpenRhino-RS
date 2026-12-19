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
  it.each(["owner","document","revision","viewport","units","plane","inPlacePlane","escape","replace"] as const)
    ("does not write after %s changes between picks",async key=>{
      const f=fixture();
      f.tool.start();
      await f.tool.point([1,2,3],f.hit());
      const before=f.hit();
      f.revoke[key]();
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
