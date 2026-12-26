import {createSweepPresentationGuardV2} from "./exactSurfacePickToolV2";
import {describe, it, expect, vi} from "vitest";
import {setViewportInteractionProfile} from "../rhino/interactionPreference";
import {WORLD_TOP_CPLANE, WORLD_FRONT_CPLANE} from "../viewport/cplane";
import type {MeasurementUnit} from "../core/measurement";
import * as THREE from "three";
import {mountExactOutputsPreviewV2,type ExactOutputsPreviewV2} from "../viewport/exactOutputsPreviewSceneV2";
import type {OffsetPairGhostV2,OffsetEdit} from "./orderedExactEditV2";
import {acceptWorkbenchMarqueeV2,createWorkbenchOffsetPairPortV2,detachedOwnershipV2,finishExactWorkbenchToolsV2} from "./useExactWorkbenchV2";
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

describe("paired Offset host presentation",()=>{
  const base={documentId:"pair",revision:1},ids=["pair-output:1","pair-output:2"];
  const committed:KernelReadProjectionV2={...base,caches:[],unavailable:[],undoDepth:1,redoDepth:0};
  const cmd:OffsetEdit={type:"curve_edit",edits:[{operation:"offset_picked",curve:"source",chart:placement,
    distance:2,both_sides:true,pick:[1,2],output_prefix:"pair-output"}]};
  function ghost():OffsetPairGhostV2{
    return {lease:{...base,owner:"pair-output",generation:1,outputs:ids.map(id=>({id,kind:"curve"}))},
      projection:{...committed,curveCaches:ids.map((entityId,i)=>({entityId,placement,representation:"line",
        positions:[[0,i,0],[2,i,0]]}))},mark:vi.fn(()=>true),commit:vi.fn(async()=>({kind:"published"})),
      cancel:vi.fn(async()=>({kind:"unchanged"}))};
  }
  it("waits for both real line draw callbacks; a partial/offscreen pass is not an acknowledgement",async()=>{
    const g=ghost(),show=vi.fn(),drawn=vi.fn(),report=vi.fn();
    let live=true;
    const {port}=createWorkbenchOffsetPairPortV2(()=>({current:()=>live,prepare:async()=>g}),show,vi.fn(),report);
    expect(await port.peek(base,cmd,()=>true)).toBe(g);port.show(g,drawn);
    const view:ExactOutputsPreviewV2=show.mock.calls[0][0],scene=new THREE.Scene(),camera=new THREE.PerspectiveCamera();
    view.rendered(ids,{...g.projection});expect(drawn).not.toHaveBeenCalled();
    const dispose=mountExactOutputsPreviewV2(scene,committed,view,()=>{});
    const lines:THREE.Line[]=[];scene.traverse(n=>{if(n instanceof THREE.Line)lines.push(n);});expect(lines).toHaveLength(2);
    const paint=(n:THREE.Line,target:object|null=null)=>n.onAfterRender({getRenderTarget:()=>target,
      getContext:()=>({isContextLost:()=>false})} as THREE.WebGLRenderer,scene,camera,n.geometry,n.material as THREE.Material,null!);
    paint(lines[1]);paint(lines[0],{});await Promise.resolve();expect(drawn).not.toHaveBeenCalled();
    paint(lines[0]);await Promise.resolve();expect(drawn).toHaveBeenCalledTimes(1);expect(drawn).toHaveBeenCalledWith(ids,g.projection);
    live=false;view.rendered(ids,g.projection);expect(drawn).toHaveBeenCalledTimes(1);
    dispose?.();port.clear();expect(report).not.toHaveBeenCalled();
    expect(g.commit).not.toHaveBeenCalled();expect(g.mark).not.toHaveBeenCalled(); // owned by the ordered tool
  });
  it("cancels a late previous incarnation and keeps the newer port's overlay",async()=>{
    const old=ghost(),fresh=ghost(),drawn=vi.fn(),report=vi.fn();let displayed:ExactOutputsPreviewV2|undefined;
    const present=(view:ExactOutputsPreviewV2)=>{displayed=view;},retire=(view:ExactOutputsPreviewV2)=>{if(displayed===view)displayed=undefined;};
    let resolve!:(g:OffsetPairGhostV2)=>void;
    const a=createWorkbenchOffsetPairPortV2(()=>({current:()=>true,prepare:()=>new Promise(r=>{resolve=r;})}),present,retire,report);
    const b=createWorkbenchOffsetPairPortV2(()=>({current:()=>true,prepare:async()=>fresh}),present,retire,report);
    const pending=a.port.peek(base,cmd,()=>true);a.port.clear();
    expect(await b.port.peek(base,cmd,()=>true)).toBe(fresh);b.port.show(fresh,drawn);
    resolve(old);expect(await pending).toBeUndefined();expect(old.cancel).toHaveBeenCalledOnce();
    a.port.clear();expect(displayed?.projection).toBe(fresh.projection);
    const obsolete=displayed!;b.port.clear();obsolete.rendered(ids,fresh.projection);
    expect(drawn).not.toHaveBeenCalled();expect(displayed).toBeUndefined();expect(fresh.cancel).not.toHaveBeenCalled();
  });
});

describe("Circle/Sweep ↔ Offset paired output arbitration",()=>{
  it("revokes a pinned surface review on entering a pair, even if the pair leaves before Confirm",()=>{
    const guard=createSweepPresentationGuardV2();
    const view={};
    const update=(pair?:string,body?:string)=>{
      const o=detachedOwnershipV2(undefined,false,pair,body);
      if(pair)guard.presentPair(view);else guard.retirePair(view);
      guard.update({array:false,union:false,box:false,ordered:false,solid:false});
      return o;
    };
    expect(update(undefined,"sweep").visible).toBe("sweep");
    const canCommit=guard.pin();expect(canCommit()).toBe(true);
    expect(update("offset","sweep")).toEqual({visible:undefined,blockPair:true,blockSurface:true});
    expect(canCommit()).toBe(false);update(undefined,"sweep");expect(canCommit()).toBe(false);
  });
  it("hands off a retired pair synchronously while keeping unrelated or newer presentation owners",()=>{
    const g=createSweepPresentationGuardV2(),empty={array:false,union:false,box:false,ordered:false,solid:false};
    const a={},b={};g.update(empty);const original=g.pin();
    g.presentPair(a);expect(original()).toBe(false);g.retirePair(a);
    const next=g.pin();expect(next()).toBe(true);g.update(empty);expect(next()).toBe(true);
    g.presentPair(b);g.retirePair(a);expect(g.pin()()).toBe(false);
    g.update({...empty,union:true});g.retirePair(b);expect(g.pin()()).toBe(false);
    g.update(empty);expect(g.pin()()).toBe(true);expect(original()).toBe(false);expect(next()).toBe(false);
  });
  it("never displays/acknowledges a pending pair while a body owns the overlay or Array takes it",()=>{
    const pair="pair",circle="circle",array="array";
    expect(detachedOwnershipV2(undefined,false,pair,undefined)).toEqual({visible:pair,blockPair:false,blockSurface:true});
    expect(detachedOwnershipV2(undefined,false,undefined,circle)).toEqual({visible:circle,blockPair:true,blockSurface:false});
    expect(detachedOwnershipV2(undefined,false,pair,circle)).toEqual({visible:undefined,blockPair:true,blockSurface:true});
    expect(detachedOwnershipV2(array,false,pair,circle)).toEqual({visible:array,blockPair:true,blockSurface:true});
    expect(detachedOwnershipV2(undefined,true,pair,undefined)).toEqual({visible:undefined,blockPair:true,blockSurface:true});
  });
});


import {createExactUnionDraftV2} from "./exactUnionDraftV2";
import type {ExactUnionReplacementV2} from "../viewport/exactUnionReplacementSceneV2";
it("routes shared finish to the painted native Boolean lease instead of swallowing Enter or falling into a competing tool",async()=>{
  const lease={documentId:"boolean-doc",revision:3},operands=["wall","window1","window2"];
  const projection:KernelReadProjectionV2={...lease,caches:[cache("wall")],unavailable:[],undoDepth:3,redoDepth:0};
  const token={...lease,owner:"native",generation:1,outputs:[{id:"wall",kind:"body" as const}],unionOperands:operands,maskedIds:operands};
  let overlay:ExactUnionReplacementV2|undefined;
  const replacement=createExactUnionDraftV2(v=>{overlay=v;},vi.fn());
  const stage=vi.fn(async()=>({kind:"preview" as const,revision:3,lease:token,projection}));
  const commit=vi.fn(async()=>({kind:"published" as const,revision:4}));
  replacement.stage({name:"BooleanDifference",command:{type:"boolean_sets",operation:"difference",targets:["wall"],tools:operands.slice(1)},
    source:projection,lease,operands,current:()=>true,controller:{
      previewUnionReplacement:stage,previewBooleanReplacement:stage,markPreviewUnionReplacementRendered:()=>true,
      commitPreviewUnionReplacement:commit,cancelPreviewOutputs:async()=>({kind:"unchanged",revision:3}),
    }});
  const ordered={active:()=>true,finish:vi.fn(()=>true)},corner={finish:vi.fn(()=>true)},curve={finish:vi.fn(async()=>true)};
  const finish=()=>finishExactWorkbenchToolsV2(replacement,ordered,corner,curve);
  expect(await finish()).toBe(true);await replacement.settled();expect(commit).not.toHaveBeenCalled();
  overlay!.rendered(["wall"],operands,projection,()=>true);
  expect(await finish()).toBe(true);await finish();await replacement.settled();
  expect(commit).toHaveBeenCalledTimes(1);expect(commit).toHaveBeenCalledWith(lease,token);
  expect(ordered.finish).not.toHaveBeenCalled();expect(corner.finish).not.toHaveBeenCalled();expect(curve.finish).not.toHaveBeenCalled();
  expect(overlay).toBeUndefined();
});
