import {beginExactSubobjectTransformV2} from "./exactGumballInteractionV2";
import {describe,expect,it,vi} from "vitest";
import {createExactMoveAppToolV2} from "./exactMoveAppToolV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {resolveExactSubobjectSelectionV2,exactSubobjectTransformCommandV2,type ExactTransformCommandV2} from "./exactTransformGestureV2";
import {exactSelectedComponentsV2} from "./exactSubobjectSetV2";
import {exactSubobjectsTransformGhostV2} from "./exactTransformGhostV2";
import {m2PreviewPlan} from "./m2PreviewV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import {createExactSelectionRetentionV2} from "./exactSelectionRetentionV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
const lease={documentId:"multi",revision:2};
const cache=(bodyId:string,x:number):KernelRenderCacheV2=>({bodyId,placement:{origin:{x,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
 positions:[[0,0,0],[2,0,0],[0,2,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],triangleFaceIds:["f1"],
 edges:[[0,0,0],[2,0,0]],edgeSegmentIds:["e1"],topologyVertices:[{id:"v1",position:[0,0,0]}]});
const view:KernelReadProjectionV2={...lease,undoDepth:2,redoDepth:0,unavailable:[],caches:[cache("a",0),cache("b",6)]};
function fixture(){
 let live:typeof lease|undefined=lease;
 const base=bindKernelViewportV2(view,()=>live),binding={...base,...bindExactSubobjectEditV2(base,()=>live)};
 const a=binding.resolve(view.caches[0]!,"face",0)!,b=binding.resolve(view.caches[1]!,"face",0)!;
 const e=binding.resolve(view.caches[0]!,"edge",0)!,v=binding.resolve(view.caches[0]!,"vertex",0)!;
 const picks=createExactInteractionSelectionV2(),frame={...lease,owner:{},cplane:WORLD_TOP_CPLANE,viewportGeneration:1};
 let session:InteractiveSessionState|null=null;
 const execute=vi.fn(async(_lease:typeof lease,_cmd:ExactTransformCommandV2|import("./exactAlignToolV2").AlignCommandV2)=>({kind:"published" as const,revision:3})),report=vi.fn();
 const tool=createExactMoveAppToolV2(()=>({read:()=>({frame,binding,selection:picks.get(),units:"m"}),readFrame:()=>frame,readSession:()=>session,setSession:s=>{session=s;},observe:()=>()=>{},execute,report}));
 return {binding,picks,a,b,e,v,tool,execute,report,expire:()=>{live=undefined;},session:()=>session};
}
describe("authentic complete component transforms",()=>{
 it("preserves both prior/current faces and writes one native transaction",async()=>{
   const t=fixture();t.picks.components(view,[t.a,t.b],"replace");
   expect(t.picks.get().body?.previous).toBe(t.a); // real two-face compatibility state
   expect(exactSelectedComponentsV2(t.picks.get())).toEqual([t.a,t.b]);
   await t.tool.explicit("Move","Delta=0,0,1");
   expect(t.execute).toHaveBeenCalledOnce();
   expect(t.execute).toHaveBeenCalledWith(lease,{type:"transform_subobjects",targets:[{kind:"face",body:"a",face:"f1"},{kind:"face",body:"b",face:"f1"}],transform:{kind:"move",world_displacement:{x:0,y:0,z:1}}});
 });
 it.each([["Rotate","Angle=10 Center=0,0,0 Axis=0,0,1","rotate_angle"],["Scale","Factor=2 Center=0,0,0","scale"]])("routes %s all mixed authenticated targets",async(name,raw,kind)=>{
   const t=fixture();t.picks.components(view,[t.a,t.e,t.v,t.b],"replace");
   await t.tool.explicit(name,raw);expect(t.execute).toHaveBeenCalledOnce();
   expect(t.execute.mock.calls[0]![1]).toMatchObject({type:"transform_subobjects",targets:[{kind:"face",body:"a",face:"f1"},{kind:"edge",body:"a",edge:"e1"},{kind:"vertex",body:"a",vertex:"v1"},{kind:"face",body:"b",face:"f1"}],transform:{kind}});
 });
 it("never falls back to the last valid pick or whole object, or copies partially",async()=>{
   const t=fixture();t.picks.components(view,[{...t.a},t.b],"replace");
   expect(resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)).toBeUndefined();
   await t.tool.explicit("Move","Delta=0,0,1");expect(t.execute).not.toHaveBeenCalled();
   t.picks.components(view,[t.a,t.b],"replace");
   await t.tool.explicit("Copy","Delta=0,0,1");expect(t.execute).not.toHaveBeenCalled();
   t.picks.solidFeature(view,[t.binding.resolveBody(view.caches[0]!)!],[t.b]);
   expect(resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)).toBeUndefined();
   t.picks.components(view,[t.a,t.b],"replace");t.expire();
   await t.tool.explicit("Move","Delta=0,0,1");expect(t.execute).not.toHaveBeenCalled();
 });
 it("uses real component display for the mixed ghost and verifies native preview body scope",()=>{
   const t=fixture();t.picks.components(view,[t.v,t.a,t.e,t.b],"replace");
   const s=resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)!;
   const ghost=exactSubobjectsTransformGhostV2(view,s.components!.map(c=>c.pick),s.center);
   expect(ghost.previewPointCount).toBe(1);expect(ghost.positions[ghost.positions.length-1]).toEqual([0,0,0]);
   expect(ghost.indices).toHaveLength(6);expect(Math.max(...ghost.indices)).toBeLessThan(ghost.positions.length-1);
   const command=exactSubobjectTransformCommandV2(s,{kind:"move",world_displacement:{x:0,y:0,z:1}},false)!;
   const plan=m2PreviewPlan(command)!;expect(plan.outputs(["a","b"],[])).toBe(true);expect(plan.outputs(["foreign"],[])).toBe(false);
   expect(m2PreviewPlan({...command,targets:[s.components![0]!.target,s.components![0]!.target]})).toBeUndefined();
 });
 it("retains both reminted face identities after one native transaction",()=>{
   const t=fixture();t.picks.components(view,[t.a,t.b],"replace");
   const next={...view,revision:3};
   let current:KernelReadProjectionV2=view;
   const retention=createExactSelectionRetentionV2(t.picks,()=>current);retention.arm();
   current=next;
   const f=(body:string)=>({body,entity:{kind:"face",id:"f1"}});
   retention.accept({lease:{documentId:lease.documentId,revision:3},projection:next,change:{upserted:["a","b"],removed:[],topology:{preserved:[{from:f("a"),to:f("a")},{from:f("b"),to:f("b")}]}}} as Parameters<typeof retention.accept>[0]);
   let received:unknown;
   const base=bindKernelViewportV2(next,()=>({documentId:lease.documentId,revision:3})),rebound={...base,...bindExactSubobjectEditV2(base,()=>({documentId:lease.documentId,revision:3}))};
   expect(retention.apply(next,target=>{received=target.subObjects;return {bodies:[],curves:[],subObjects:target.subObjects.map(s=>rebound.resolve(next.caches.find(c=>c.bodyId===s.bodyId)!,"face",0)!)}})).toBe(true);
   expect(received).toEqual([{bodyId:"a",kind:"face",id:"f1"},{bodyId:"b",kind:"face",id:"f1"}]);
   expect(exactSelectedComponentsV2(t.picks.get()).map(p=>[p.bodyId,p.revision])).toEqual([["a",3],["b",3]]);
 });
});

describe("Gumball uses the complete exact draft",()=>{
 const delta=(z:number)=>({mode:"translate" as const,translate:[0,0,z] as [number,number,number],rotateDeg:[0,0,0] as [number,number,number],scale:[1,1,1] as [number,number,number],pivot:[0,0,0] as [number,number,number],copy:false});
 it("coalesces movement and confirms the same native multi-body packet once",async()=>{
   vi.useFakeTimers();
   try{
     const t=fixture();t.picks.components(view,[t.a,t.b],"replace");
     const selection=resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)!;
     const peek=vi.fn(async(_l:typeof lease,_c:import("./m2ToolPortsV2").M2Command)=>({lease,bodies:view.caches,curves:[],points:[]}));
     const paint=vi.fn((ghost:(import("./m2ToolPortsV2").M2Ghost&import("./splitResultPreviewV2").PreviewFrameV2)|undefined)=>ghost?.rendered?.());
     const commit=vi.fn(async(_c:ExactTransformCommandV2)=>{});
     const draft=beginExactSubobjectTransformV2(selection,lease,()=>true,{peek,paint},commit,vi.fn())!;
     draft.sample(delta(.5));draft.sample(delta(1));draft.sample(delta(2));
     await vi.advanceTimersByTimeAsync(80);
     expect(peek).toHaveBeenCalledOnce();
     draft.finish(delta(2));draft.finish(delta(2));
     await vi.advanceTimersByTimeAsync(0);
     expect(commit).toHaveBeenCalledOnce();
     expect(commit.mock.calls[0]?.[0]).toEqual(peek.mock.calls[0]?.[1]);
     expect(commit.mock.calls[0]?.[0]).toMatchObject({type:"transform_subobjects",targets:[{body:"a"},{body:"b"}]});
   }finally{vi.useRealTimers();}
 });
 it("retired selection or Escape never publishes a delayed native preview",async()=>{
   const t=fixture();t.picks.components(view,[t.a,t.b],"replace");
   const selection=resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)!;
   let complete!:(value:import("./m2ToolPortsV2").M2Ghost)=>void;
   const peek=vi.fn(()=>new Promise<import("./m2ToolPortsV2").M2Ghost>(r=>{complete=r;}));
   const paint=vi.fn(),commit=vi.fn(async()=>{});
   let live=true;
   const draft=beginExactSubobjectTransformV2(selection,lease,()=>live,{peek,paint},commit,vi.fn())!;
   draft.finish(delta(1));live=false;draft.cancel();
   complete({lease,bodies:view.caches,curves:[],points:[]});
   await vi.waitFor(()=>expect(peek).toHaveBeenCalledOnce());
   await Promise.resolve();
   expect(commit).not.toHaveBeenCalled();
   expect(paint.mock.lastCall?.[0]).toBeUndefined();
 });
});

describe("native SubD face Alt-copy proposal",()=>{
 const d=(z:number)=>({mode:"translate" as const,translate:[0,0,z] as [number,number,number],
   rotateDeg:[0,0,0] as [number,number,number],scale:[1,1,1] as [number,number,number],
   pivot:[0,0,0] as [number,number,number],copy:true});
 it("mints one output identity, draws actual copied-cage proposal and commits the identical command",async()=>{
   vi.useFakeTimers();
   try{
     const t=fixture();t.picks.components(view,[t.a],"replace");
     const selection=resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)!;
     const peek=vi.fn(async(_l:typeof lease,_c:import("./m2ToolPortsV2").M2Command)=>({lease,bodies:view.caches,curves:[],points:[]}));
     const paint=vi.fn((ghost:(import("./m2ToolPortsV2").M2Ghost&import("./splitResultPreviewV2").PreviewFrameV2)|undefined)=>ghost?.rendered?.());
     const commit=vi.fn(async(_c:ExactTransformCommandV2)=>{});
     const draft=beginExactSubobjectTransformV2(selection,lease,()=>true,{peek,paint},commit,vi.fn(),true)!;
     draft.sample(d(0));await vi.advanceTimersByTimeAsync(80);
     draft.sample(d(2));await vi.advanceTimersByTimeAsync(80);
     expect(peek).toHaveBeenCalledTimes(2);
     const initial=peek.mock.calls[0]![1],last=peek.mock.calls[1]![1];
     expect(initial).toMatchObject({type:"extract_subobject",source:{kind:"face",body:"a",face:"f1"},world_displacement:{x:0,y:0,z:0}});
     expect(last).toMatchObject({type:"extract_subobject",source:{kind:"face",body:"a",face:"f1"},output_id:initial.output_id,world_displacement:{x:0,y:0,z:2}});
     draft.finish(d(2));draft.finish(d(2));await vi.advanceTimersByTimeAsync(0);
     expect(commit).toHaveBeenCalledOnce();expect(commit).toHaveBeenCalledWith(last);
   }finally{vi.useRealTimers();}
 });
 it("does not publish a retired native Alt face copy or enable generic component-copy drafts",async()=>{
   const t=fixture();t.picks.components(view,[t.a],"replace");
   const selection=resolveExactSubobjectSelectionV2(t.picks.get(),t.binding)!;
   const peek=vi.fn(async()=>({lease,bodies:view.caches,curves:[],points:[]}));
   const paint=vi.fn(),commit=vi.fn(async()=>{});
   const generic=beginExactSubobjectTransformV2(selection,lease,()=>true,{peek,paint},commit,vi.fn())!;
   generic.finish(d(1));expect(peek).not.toHaveBeenCalled();expect(commit).not.toHaveBeenCalled();
   const copy=beginExactSubobjectTransformV2(selection,lease,()=>true,{peek,paint},commit,vi.fn(),true)!;
   copy.finish(d(1));copy.cancel();await Promise.resolve();await Promise.resolve();
   expect(commit).not.toHaveBeenCalled();expect(paint.mock.lastCall?.[0]).toBeUndefined();
 });
});
