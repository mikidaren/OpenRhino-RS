import {describe, it, expect, vi} from "vitest";
import {setViewportInteractionProfile} from "../rhino/interactionPreference";
import {WORLD_TOP_CPLANE, WORLD_FRONT_CPLANE} from "../viewport/cplane";
import type {MeasurementUnit} from "../core/measurement";
import {acceptWorkbenchMarqueeV2} from "./useExactWorkbenchV2";
import {capturePrimitiveAuthorityV2} from "./useExactPointToolsV2";
import {createExactLineStartGateV2} from "./exactLineAppToolV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import type {KernelReadProjectionV2, KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {DocumentStore} from "./documentStore";
import {createExactAppSessionV2, runExactAppPrimitiveV2} from "./exactAppSessionV2";

const placement = {origin:{x:10,y:20,z:0}, x_axis:{x:0,y:1,z:0}, y_axis:{x:-1,y:0,z:0}, normal:{x:0,y:0,z:1}};
function cache(bodyId:string): KernelRenderCacheV2 {
  return {bodyId, placement, positions:[[0,0,0],[2,0,0],[0,2,0]], normals:[[0,0,1],[0,0,1],[0,0,1]],
    indices:[0,1,2], edges:[[0,0,0],[2,0,0]], triangleFaceIds:["f"], edgeSegmentIds:["e"]};
}
function blankHost() {
  const store = new DocumentStore("m"), primitiveGate = createExactLineStartGateV2();
  let units:MeasurementUnit = "m", plane=WORLD_TOP_CPLANE, writable=true, grouped=false;
  return {documentStore:store, primitiveGate, readUnits:()=>units, readPlane:()=>plane,
    isDefaultLayerWritable:()=>writable, isGrouped:()=>grouped,
    changeUnit:()=>{units="mm";}, changePlane:()=>{plane=WORLD_FRONT_CPLANE;},
    lock:()=>{writable=false;}, group:()=>{grouped=true;}};
}

describe("exact workbench ownership", () => {
  it("combines only minted picks and preserves the original snapshot for blank modifiers and retired projections", () => {
    const lease={documentId:"cad",revision:2}, cacheA=cache("A"), cacheB=cache("B");
    const view:KernelReadProjectionV2={...lease,caches:[cacheA,cacheB],unavailable:[],undoDepth:2,redoDepth:0};
    const body=bindKernelViewportV2(view,()=>lease), bound={...body,...bindExactSubobjectEditV2(body,()=>lease)};
    const a=body.resolveBody(cacheA)!, b=body.resolveBody(cacheB)!, picks=createExactInteractionSelectionV2(), render=vi.fn();
    picks.subscribe(render);
    expect(acceptWorkbenchMarqueeV2(bound,lease,view,picks,{bodies:[a,{...b}],curves:[]},"replace")).toBe(true);
    expect(picks.get().body?.pick).toBe(a);
    expect(acceptWorkbenchMarqueeV2(bound,lease,view,picks,{bodies:[b],curves:[]},"add")).toBe(true);
    const before=picks.get();
    expect(before.group?.bodies).toEqual([a,b]);
    for (const mode of ["add","remove","toggle"] as const)
      expect(acceptWorkbenchMarqueeV2(bound,lease,view,picks,{bodies:[],curves:[]},mode)).toBe(false);
    expect(acceptWorkbenchMarqueeV2(bound,lease,{...view},picks,{bodies:[a],curves:[]},"replace")).toBe(false);
    expect(acceptWorkbenchMarqueeV2(bound,{...lease,revision:3},view,picks,{bodies:[],curves:[]},"replace")).toBe(false);
    expect(picks.get()).toBe(before);
    expect(render).toHaveBeenCalledTimes(2);
    acceptWorkbenchMarqueeV2(bound,lease,view,picks,{bodies:[],curves:[]},"replace");
    expect(picks.get()).toEqual({});
  });

  it.each(["unit","plane","locked layer","group","new command","escape","viewport switch"] as const)(
    "does not open or edit on a stale %s while the first Box waits for its worker", async change => {
      const host=blankHost(), messages:string[]=[];
      let ready!:()=>void;const warmup=new Promise<void>(resolve=>{ready=resolve;});
      const operation=createExactAppSessionV2(host.documentStore,false,()=>({
        warmup:()=>warmup,dispose:()=>{},async send(input) { messages.push(input); throw Error("stale operation reached the kernel"); },
      }),()=>"cad");
      setViewportInteractionProfile("rhino");
      const ticket=capturePrimitiveAuthorityV2(host);
      const report=vi.fn();
      const task=runExactAppPrimitiveV2({...ticket, name:"Box", raw:"Width=1 Depth=1 Height=1", operation,
        argsOnly:false, pickAllowed:true, canStart:()=>true, eligible:()=>true, id:()=>"box", arm:vi.fn(), report});
      switch(change) {
        case "unit":host.changeUnit();break;
        case "plane":host.changePlane();break;
        case "locked layer":host.lock();break;
        case "group":host.group();break;
        case "new command":capturePrimitiveAuthorityV2(host);break;
        case "escape":host.primitiveGate.reset();break;
        case "viewport switch":setViewportInteractionProfile("sketchup");setViewportInteractionProfile("rhino");break;
      }
      ready();
      await task;
      expect(messages).toEqual([]);
      expect(host.documentStore.getKernelReadProjectionV2()).toBeUndefined();
      expect(report).not.toHaveBeenCalledWith("published");
    });
});
