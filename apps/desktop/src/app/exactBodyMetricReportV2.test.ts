import {describe,it,expect,vi} from "vitest";
import {reportExactBodyMetricV2} from "./exactBodyMetricReportV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
import type {InspectorMassV2} from "./inspectorMassV2";

const lease={documentId:"metrics",revision:3},id="native";
const interval:InspectorMassV2={volumeM3:null,areaM2:{method:"certified_interval",lower:1.234567890123456,upper:1.234567890123457},
  boundsM:{method:"certified_interval",minLo:[0,0,0],minHi:[.001,.001,.001],maxLo:[2,3,0],maxHi:[2.001,3.001,.001]}};
const box:InspectorMassV2={volumeM3:24,areaM2:{method:"analytic_numeric",value:52},
  boundsM:{method:"analytic_numeric",minLo:[0,0,0],minHi:[0,0,0],maxLo:[2,3,4],maxHi:[2,3,4]}};
function reply(value:InspectorMassV2,entityId=id){
  return {kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,...lease,result:{op:"inspect_mass_properties",entityId,...value}})} as const;
}
const bodyDisplay={kind:"body",status:"ready",
  placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]};
type Args=Parameters<typeof reportExactBodyMetricV2>[0];
function deferred<T>(){let resolve!:(v:T)=>void;const pending=new Promise<T>(r=>resolve=r);return {pending,resolve};}
function fixture(native=interval){
  const view=projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",undoDepth:1,redoDepth:0,
    views:[{entityId:id,display:bodyDisplay}]}},lease)!;
  let activeLease:typeof lease|undefined=lease,allowed=true,ready=true,owns=true;
  const binding=bindKernelViewportV2(view,()=>activeLease);
  const original={pick:binding.resolveBody(view.caches[0])!,intent:"body" as const};
  let selected:Args["selection"]=original;
  const send=vi.fn(async(_input:string)=>reply(native)),query=vi.fn(async(_lease:unknown,_intent:unknown):Promise<unknown>=>({kind:"rejected"}));
  const owner={client:{send},controller:{queryMeasurement:query,canSave:()=>ready}};
  let currentOwner=owner;
  const operation={active:()=>currentOwner,current:()=>activeLease} as unknown as Args["operation"];
  const report=vi.fn();
  const bound={...binding,bodyEditSelection:(pick:typeof original.pick)=>owns?binding.bodyEditSelection(pick):undefined};
  const run=(name:Args["name"],selection:Args["selection"]=original)=>reportExactBodyMetricV2({
    name,raw:"",units:"mm",operation,view:bound,selection,readSelection:()=>selected,authorized:()=>allowed,report,
  });
  return {run,report,send,query,original,revoke:()=>{allowed=false;},retire:()=>{activeLease=undefined;},
    replaceOwner:()=>{currentOwner={...owner};},changeSelection:()=>{selected=undefined;},
    loseProof:()=>{owns=false;},busy:()=>{ready=false;}};
}
describe("exact selected-body metric report",()=>{
  it("keeps open area endpoints and extrema in original SI, with unavailable volume and centroid and no solid query",async()=>{
    const f=fixture();
    await f.run("Area");
    expect(f.report).toHaveBeenLastCalledWith("result","Exact Area: certified interval [1.234567890123456, 1.234567890123457] m².");
    await f.run("Volume");expect(f.report).toHaveBeenLastCalledWith("info","Exact Volume: unavailable.");
    await f.run("MassProperties");
    expect(f.report).toHaveBeenLastCalledWith("result",expect.stringContaining("volume unavailable; centroid unavailable; bounds certified intervals ([0, 0.001] m"));
    expect(f.send).toHaveBeenCalledTimes(3);
    expect(JSON.parse(f.send.mock.calls[0][0])).toMatchObject({op:"inspect_mass_properties",entityId:id,expectedRevision:3});
    expect(f.query).not.toHaveBeenCalled();
  });
  it("preserves native closed metrics if a centroid is unavailable, rather than fabricating one",async()=>{
    const f=fixture(box);await f.run("MassProperties");
    expect(f.query).toHaveBeenCalledOnce();
    expect(f.report).toHaveBeenLastCalledWith("result",expect.stringContaining("area 52000000 mm²; volume 24000000000 mm³; centroid unavailable; bounds"));
  });
  it("keeps finite native SI values if a display unit scale would overflow",async()=>{
    const f=fixture({...box,areaM2:{method:"analytic_numeric",value:Number.MAX_VALUE},volumeM3:Number.MAX_VALUE});
    await f.run("Area");expect(f.report).toHaveBeenLastCalledWith("result","Exact Area: "+String(Number.MAX_VALUE)+" m².");
    await f.run("Volume");expect(f.report).toHaveBeenLastCalledWith("result","Exact Volume: "+String(Number.MAX_VALUE)+" m³.");
  });
  it("refuses forged body, revoked authorization, and busy owner before sending any native request",async()=>{
    for(const reject of ["forged","revoked","busy"] as const){
      const f=fixture();
      if(reject==="forged")await f.run("Area",{...f.original,pick:{...f.original.pick}});
      if(reject==="revoked"){f.revoke();await f.run("Area");}
      if(reject==="busy"){f.busy();await f.run("Area");}
      expect(f.send).not.toHaveBeenCalled();expect(f.query).not.toHaveBeenCalled();
      expect(f.report.mock.lastCall?.[0]).not.toBe("result");
    }
  });
  it("discards every stale response even if numerical revision stays the same",async()=>{
    for(const invalidate of ["revoke","retire","replaceOwner","changeSelection","loseProof","busy"] as const){
      const f=fixture(),wait=deferred<ReturnType<typeof reply>>();
      f.send.mockReturnValueOnce(wait.pending);
      const outcome=f.run("Area");
      await Promise.resolve();expect(f.send).toHaveBeenCalledOnce();
      f[invalidate]();wait.resolve(reply(interval));await outcome;
      expect(f.report.mock.calls).toEqual([["info","Area: selection or document changed; measure again."]]);
    }
  });
  it("re-checks the current selection/authorization after the secondary closed centroid request",async()=>{
    const f=fixture(box),wait=deferred<unknown>(),entered=deferred<void>();
    f.query.mockImplementationOnce(()=>{entered.resolve();return wait.pending;});
    const outcome=f.run("MassProperties");await entered.pending;
    f.changeSelection();
    wait.resolve({kind:"measurement",measurement:{kind:"body",metric:"mass_properties",value:{centroidM:{x:1,y:1,z:1}}}});
    await outcome;
    expect(f.report.mock.calls).toEqual([["info","MassProperties: selection or document changed; measure again."]]);
  });
  it("refuses wrong entity reply and never substitutes a display-derived area",async()=>{
    const f=fixture();f.send.mockResolvedValueOnce(reply(interval,"foreign"));
    await f.run("Area");expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("No display approximation was used"));
    expect(f.query).not.toHaveBeenCalled();
  });
});
