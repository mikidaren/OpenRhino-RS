import {expect,it,vi} from "vitest";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {applyExactArrayOutcomeV2,startExactArrayV2} from "./exactArrayToolV2";
import type {KernelCurveRenderCacheV2,KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {applyInteractivePoint,applyInteractiveTextInput,computeInteractivePreview,finishInteractiveSession} from "../rhino/interactive";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState as State} from "../types/blueprint";

type Selection=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
const lease={documentId:"array",revision:7};
const cache:KernelRenderCacheV2={bodyId:"solid",placement:{
  origin:{x:10,y:20,z:30},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["top"],edgeSegmentIds:["edge"],
};
const surface:KernelRenderCacheV2={...cache,bodyId:"open-plane"};
const curve:KernelCurveRenderCacheV2={entityId:"line",representation:"line",placement:cache.placement,
  positions:[[2,3,1],[5,2,1]]};
const view:KernelReadProjectionV2={...lease,caches:[cache,surface],curveCaches:[curve],
  unavailable:[],undoDepth:0,redoDepth:0};
const click=(s:State,p:[number,number,number])=>applyInteractivePoint(s,p,"Default",[]).session!;
const textOutcome=(s:State,value:string)=>applyInteractiveTextInput(s,value,[0,0,0],"Default",[]);
const text=(s:State,value:string)=>textOutcome(s,value).session!;
const setup=(name:"Array"|"ArrayLinear"|"ArrayPolar",selected=true,plane=WORLD_TOP_CPLANE)=>{
  const binding=bindKernelViewportV2(view,()=>lease);
  const linePick={...lease,kind:"curve" as const,entityId:"line"};
  binding.mintCurveAuthority(linePick,()=>true);
  const original:Selection={view,group:{bodies:[binding.resolveBody(cache)!,binding.resolveBody(surface)!],curves:[linePick]}};
  let selection=selected?original:{};
  type Receipt = {kind:"published";revision:number} | {kind:"rejected";code:string;message:string};
  const execute=vi.fn(async (_lease:unknown,_packet:unknown):Promise<Receipt>=>({kind:"published",revision:8}));
  const bridge={controller:{canSave:()=>true,execute}};
  const owner={active:()=>bridge,current:()=>lease} as unknown as ReturnType<typeof createExactAppSessionV2>;
  const report=vi.fn();
  return {session:startExactArrayV2(name,binding,()=>selection,owner,()=>plane,report).session!,
    select:(value=original)=>{selection=value;},execute,report};
};

const xyz=(x:number,y:number,z:number)=>({x,y,z});
const ghosts=(s:State,hover:[number,number,number])=>computeInteractivePreview(s,hover,[]);
function expectOneBatch(context:ReturnType<typeof setup>, copies:number, pattern:unknown) {
  expect(context.execute).toHaveBeenCalledTimes(1);
  expect(context.execute).toHaveBeenCalledWith(lease,{
    type:"array_batch", targets:[
      {kind:"entity",id:"solid"},{kind:"entity",id:"open-plane"},{kind:"entity",id:"line"},
    ],pattern,outputs:Array.from({length:copies*3},()=>({
      kind:"entity",entity_id:expect.any(String),object_id:null,
    })),
  });
  const packet=context.execute.mock.calls[0]![1] as {outputs:{entity_id:string}[]};
  expect(new Set(packet.outputs.map(o=>o.entity_id)).size).toBe(copies*3);
}

it("authenticates postselection, ghosts mixed linear copies and submits one native batch only after confirmation",()=>{
  const context=setup("ArrayLinear",false);
  let s=context.session;
  expect(finishInteractiveSession(s,"Default").session).toBe(s);
  context.select();
  s=finishInteractiveSession(s,"Default").session!;
  s=click(text(s,"3"),[1,2,5]);
  const preview=ghosts(s,[2,4,8]);
  expect(preview.meshes.map(m=>m.positions[0])).toEqual([[11,22,33],[11,22,33],[12,24,36],[12,24,36]]);
  expect(preview.curves.map(c=>c.points[0])).toEqual([xyz(13,25,34),xyz(14,27,37)]);
  s=click(s,[2,4,8]);
  expect(context.execute).not.toHaveBeenCalled();
  const ready=finishInteractiveSession(s,"Default");
  applyExactArrayOutcomeV2(s.exactArray!,ready);
  applyExactArrayOutcomeV2(s.exactArray!,ready);
  expectOneBatch(context,2,{kind:"linear",world_step:xyz(1,2,3),copies:2});
});

it("previews rectangular spacings and sends native inclusive counts and world step vectors",()=>{
  const context=setup("Array");
  let s=["2","2","2"].reduce(text,context.session);
  s=click(s,[3,5,0]);
  expect(ghosts(s,[-1,10,0]).dimensionLabel).toContain("X -4 m · Y 5 m");
  s=click(s,[-1,10,0]);
  expect(ghosts(s,[3,5,-2]).dimensionLabel).toContain("Z -2 m");
  s=text(s,"ZSpacing=-2m");
  const preview=ghosts(s,[100,100,0]);
  expect(preview.meshes).toHaveLength(14);
  expect(preview.curves.map(c=>c.points[0])).toContainEqual(xyz(8,28,29));
  expect(context.execute).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  expectOneBatch(context,7,{kind:"rectangular",counts:[2,2,2],world_steps:[xyz(-4,0,0),xyz(0,5,0),xyz(0,0,-2)]});
});

it("refuses stale selection without leaving previews or sending a command",()=>{
  const context=setup("Array");
  let s=["2","2","1"].reduce(text,context.session);
  s=click(click(s,[0,0,0]),[4,5,0]);
  expect(ghosts(s,[100,100,0]).meshes).toHaveLength(6);
  context.select({});
  expect(ghosts(s,[0,0,0]).meshes).toEqual([]);
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  expect(context.execute).not.toHaveBeenCalled();
  expect(context.report).toHaveBeenCalledWith("info",expect.stringMatching(/stale selection/));
});

it("keeps the center, count, angle and confirmation steps separate and rotates mixed copies",()=>{
  const context=setup("ArrayPolar");
  const center=click(context.session,[10,20,30]);
  const count=text(center,"4");
  const preview=text(count,"360");
  expect(context.execute).not.toHaveBeenCalled();
  expect(ghosts(preview,[15,20,30]).curves).toHaveLength(3);
  const rotated=ghosts(preview,[15,20,30]).curves[0]!.points[0]!;
  expect(rotated.x).toBeCloseTo(7);
  expect(rotated.y).toBeCloseTo(22);
  expect(rotated.z).toBeCloseTo(31);
  applyExactArrayOutcomeV2(preview.exactArray!,finishInteractiveSession(preview,"Default"));
  expectOneBatch(context,3,{kind:"polar",world_pivot:xyz(10,20,30),world_axis:xyz(0,0,1),quarter_turn_step:1,copies:3});
});

it("rejects non-quarter-turn polar steps without previewing or applying inaccurate copies",()=>{
  const context=setup("ArrayPolar");
  const count=text(click(context.session,[0,0,0]),"3");
  const refusal=textOutcome(count,"360");
  expect(refusal.status).toBe("continue");
  expect(refusal.logMessage).toMatch(/quarter turns/);
  expect(ghosts(refusal.session!,[15,20,30]).curves).toEqual([]);
  expect(finishInteractiveSession(refusal.session!,"Default").status).toBe("continue");
  expect(context.execute).not.toHaveBeenCalled();
});

it("uses the active CPlane's signed normal for polar stations",()=>{
  const context=setup("ArrayPolar",true,WORLD_FRONT_CPLANE);
  const ready=text(text(click(context.session,[1,2,3]),"2"),"90");
  applyExactArrayOutcomeV2(ready.exactArray!,finishInteractiveSession(ready,"Default"));
  expectOneBatch(context,1,{kind:"polar",world_pivot:xyz(1,2,3),world_axis:xyz(0,-1,0),quarter_turn_step:1,copies:1});
});

it("surfaces the exact kernel refusal without retrying through the legacy path",async()=>{
  const context=setup("Array");
  context.execute.mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",
    message:"batch array: active rectangular steps must be exactly orthogonal"});
  const s=click(click(["2","2","1"].reduce(text,context.session),[0,0,0]),[4,5,0]);
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  await Promise.resolve();
  expect(context.report).toHaveBeenCalledWith("error",expect.stringMatching(/exactly orthogonal/));
  expect(context.execute).toHaveBeenCalledTimes(1);
});
