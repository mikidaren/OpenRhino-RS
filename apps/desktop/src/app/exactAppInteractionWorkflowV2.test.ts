import {describe,it,expect,vi} from "vitest";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {resolveExactAppTargetV2} from "./exactAppSessionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {approveStandaloneNewV2,createProjectReplace} from "./projectPersistence";
import {DocumentStore} from "./documentStore";
import {EMPTY_GRAPH,DEFAULT_LAYERS} from "./constants";

const lease={documentId:"doc",revision:2};
const cache:KernelRenderCacheV2={bodyId:"box",placement:{origin:{x:10,y:20,z:0},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[2,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[2,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]};
const view:KernelReadProjectionV2={...lease,caches:[cache],curveCaches:[{entityId:"line",representation:"line",
  placement:cache.placement,positions:[[0,0,0],[0,0,1]]}],unavailable:[],undoDepth:2,redoDepth:0};
const curve=Object.freeze({...lease,kind:"curve" as const,entityId:"line"});
const binding=bindKernelViewportV2(view,()=>lease);
const isStoredCurve=(p:Parameters<typeof binding.ownsCurve>[0])=>p===curve;
const bound=bindExactSubobjectEditV2(binding,()=>lease);
const pick=bound.resolve(cache,"face",0)!;
const blank={bodies:[],curves:[]};
const batchIds=(state:ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>,
    using=view,ownsCurve=isStoredCurve) => resolveExactBatchSelectionV2(state,{...binding,view:using,ownsCurve})?.targets.map(row=>row.id);

describe("exact App selections",()=>{
  it("clears body, curve and grouped selections synchronously and notifies the rendering store",()=>{
    const picks=createExactInteractionSelectionV2(),render=vi.fn();
    picks.subscribe(render);
    picks.body(view,{intent:"body",pick});
    expect(batchIds(picks.get())).toEqual(["box"]);
    picks.curve(view,curve);
    expect(picks.get().body).toBeUndefined();
    expect(batchIds(picks.get())).toEqual(["line"]);
    picks.marquee(view,{bodies:[pick],curves:[curve,curve]},"replace");
    expect(picks.get().group).toEqual({bodies:[pick],curves:[curve]});
    expect(batchIds(picks.get())).toEqual(["box","line"]);
    picks.clear();
    expect(picks.get()).toEqual({});
    expect(render).toHaveBeenCalledTimes(4);
  });
  it("modified blank hits preserve the original proof; replace clears, toggle and remove operate on typed entities",()=>{
    const picks=createExactInteractionSelectionV2();picks.body(view,{intent:"body",pick});
    const original=picks.get();
    for (const mode of ["toggle","add","remove"] as const) picks.marquee(view,blank,mode);
    expect(picks.get()).toBe(original);
    picks.marquee(view,{bodies:[],curves:[curve]},"add");
    expect(picks.get().group?.bodies[0]).toBe(pick);
    picks.marquee(view,{bodies:[pick],curves:[]},"toggle");
    expect(picks.get().curve).toBe(curve);
    picks.marquee(view,blank,"replace");expect(picks.get()).toEqual({});
  });
  it("accepts the marquee body only as a whole-body proof, including on toolbar operations",()=>{
    const fromMarquee=binding.resolveBody(cache)!;
    expect(bound.owns(fromMarquee)).toBe(true);
    expect(bound.owns({...fromMarquee})).toBe(false);
    const picks=createExactInteractionSelectionV2();
    picks.marquee(view,{bodies:[fromMarquee],curves:[]},"replace");
    expect(batchIds(picks.get(),view,binding.ownsCurve)).toEqual(["box"]);
    expect(resolveExactAppTargetV2(binding,picks.get().body)?.targetSelection.targets).toEqual([{kind:"body",bodyId:"box"}]);
    expect(resolveExactAppTargetV2(binding,{pick:fromMarquee,intent:"subObject"})).toBeUndefined();
    expect(bound.prepare("OffsetFace","Distance=1","m",{intent:"subObject",picks:[fromMarquee]})).toEqual({kind:"rejected",reason:"foreignPick"});
  });
  it("rejects a forged member, but supports deleting linked objects atomically",()=>{
    const picks=createExactInteractionSelectionV2();
    picks.marquee(view,{bodies:[pick],curves:[{...curve}]},"replace");
    expect(batchIds(picks.get())).toBeUndefined();
    const color=[0,0,0,255] as const;
    const imported:KernelReadProjectionV2={...view,documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,
      sourceOmissions:[],materials:[],groups:[],definitions:[],instances:[],definitionViews:[],
      layers:[{id:"layer",name:"Layer",parent:null,material:null,color,plot_color:color,plot_weight_mm:0,
        visible:true,locked:false,expanded:false}],
      objects:[{id:"object",entityId:"line",name:"Line",layer:"layer",owner:{kind:"model"},mode:"normal",
        material:null,material_source:"layer"}],
    }};
    picks.marquee(imported,{bodies:[pick],curves:[curve]},"replace");
    expect(batchIds(picks.get(),imported)).toEqual(["box","line"]);
  });
  it("delete requires the whole selected object from this committed view",()=>{
    const picks=createExactInteractionSelectionV2();
    picks.body(view,{pick,intent:"subObject"});
    expect(batchIds(picks.get())).toBeUndefined();
    picks.body(view,{pick:{...pick},intent:"body"});
    expect(batchIds(picks.get())).toBeUndefined();
    picks.curve(view,curve);
    expect(batchIds(picks.get(),{...view})).toBeUndefined();
    picks.curve(view,{...curve,entityId:""});
    expect(batchIds(picks.get())).toBeUndefined();
  });
});

it("only a still-current confirmed New may bypass exact replacement refusal; failed publication keeps the old UI",async()=>{
  const store=new DocumentStore(),order:string[]=[];let write=false,live=true;
  const start=createProjectReplace({store,legacyKernel:()=>null,interactive:()=>false,currentProjectName:()=>"before",
    readCurrentSaveProject:()=>({}),rustProjectLocked:()=>true,refuseRustReplacement:()=>true,hasProjectWork:()=>true,
    blankLayoutSheet:undefined,confirm:()=>false,lang:"en",log:vi.fn(),setStatus:vi.fn(),adoptV2:vi.fn(),setPendingCold:vi.fn(),
    publish:(_patch,_cold,proof)=>{expect(proof?.view).toBe(view);order.push("write");return write;},
    resetBeforeLegacyPublish:()=>{order.push("reset");},afterPublish:async()=>{order.push("ready");return {ready:true,visibilityOnOpen:null};}});
  const ticket={current:()=>true,unchanged:()=>true},payload={kind:"legacy" as const,
    project:{schemaVersion:2 as const,app:"TOMO3D" as const,savedAt:"",name:"Untitled",meshes:[],curves:[],layers:DEFAULT_LAYERS,activeLayer:"Default",blueprint:EMPTY_GRAPH}};
  const proof={view,current:()=>live};
  expect(await start(ticket,payload,undefined,true)).toBe(false);
  expect(await start(ticket,payload,"file",true,undefined,proof)).toBe(false);
  live=false;expect(await start(ticket,payload,undefined,true,undefined,proof)).toBe(false);
  expect(order).toEqual([]);
  live=true;expect(await start(ticket,payload,undefined,true,undefined,proof)).toBe(false);
  expect(order).toEqual(["write"]);
  write=true;expect(await start(ticket,payload,undefined,true,undefined,proof)).toBe(true);
  expect(order).toEqual(["write","write","reset","ready"]);
});


it("a refused or cancelled New keeps a live picker usable; a queued final point cannot write after a refusal",()=>{
  const cancel=vi.fn(),dialog=vi.fn(()=>false);
  expect(approveStandaloneNewV2(()=>true,()=>true,dialog,()=>true,cancel)).toBe(false);
  expect(dialog).not.toHaveBeenCalled();expect(cancel).not.toHaveBeenCalled();
  expect(approveStandaloneNewV2(()=>false,()=>true,dialog,()=>true,cancel)).toBe(false);
  expect(dialog).toHaveBeenCalledOnce();expect(cancel).not.toHaveBeenCalled();
  expect(approveStandaloneNewV2(()=>true,()=>true,dialog,()=>false,cancel)).toBe(false);
  expect(cancel).toHaveBeenCalledOnce();
});
