import {expect,it,vi} from "vitest";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {applyExactArrayOutcomeV2,startExactArrayV2} from "./exactArrayToolV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {applyInteractivePoint,applyInteractiveTextInput,computeInteractivePreview,finishInteractiveSession} from "../rhino/interactive";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState as State} from "../types/blueprint";

type Selection=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
const lease={documentId:"array",revision:7};
const cache:KernelRenderCacheV2={bodyId:"solid",placement:{
  origin:{x:10,y:20,z:30},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["top"],edgeSegmentIds:["edge"],
};
const view:KernelReadProjectionV2={...lease,caches:[cache],unavailable:[],undoDepth:0,redoDepth:0};
const click=(s:State,p:[number,number,number])=>applyInteractivePoint(s,p,"Default",[]).session!;
const text=(s:State,value:string)=>applyInteractiveTextInput(s,value,[0,0,0],"Default",[]).session!;
const setup=(name:"Array"|"ArrayLinear",selected=true)=>{
  const binding=bindKernelViewportV2(view,()=>lease);
  const original:Selection={view,body:{intent:"body",pick:binding.resolveBody(cache)!}};
  let selection=selected?original:{};
  const copy=vi.fn(async()=>({kind:"published",revision:8}));
  const bridge={controller:{canSave:()=>true,copyBodiesTranslated:copy}};
  const owner={active:()=>bridge,current:()=>lease} as unknown as ReturnType<typeof createExactAppSessionV2>;
  const report=vi.fn();
  return {session:startExactArrayV2(name,binding,()=>selection,owner,()=>WORLD_TOP_CPLANE,report).session!,
    select:(value=original)=>{selection=value;},copy,report};
};

it("authenticates postselection, stages all linear copies visually without writing and submits once",()=>{
  const context=setup("ArrayLinear",false);
  let s=context.session;
  expect(finishInteractiveSession(s,"Default").session).toBe(s);
  context.select();
  s=finishInteractiveSession(s,"Default").session!;
  s=click(text(s,"3"),[1,2,5]);
  const preview=computeInteractivePreview(s,[2,4,8],[]);
  expect(preview.meshes.map(m=>m.positions[0])).toEqual([[11,22,33],[12,24,36]]);
  s=click(s,[2,4,8]);
  expect(context.copy).not.toHaveBeenCalled();
  const ready=finishInteractiveSession(s,"Default");
  applyExactArrayOutcomeV2(s.exactArray!,ready);
  applyExactArrayOutcomeV2(s.exactArray!,ready);
  expect(context.copy).toHaveBeenCalledTimes(1);
  expect(context.copy).toHaveBeenCalledWith(lease,[
    {sourceId:"solid",newBodyId:expect.any(String),displacement:{x:1,y:2,z:3}},
    {sourceId:"solid",newBodyId:expect.any(String),displacement:{x:2,y:4,z:6}},
  ]);
});

it("refuses a stale exact selection and previews a rectangular cell before confirming",()=>{
  const context=setup("Array");
  let s=["2","2","1"].reduce(text,context.session);
  s=click(click(s,[0,0,0]),[4,5,0]);
  expect(computeInteractivePreview(s,[100,100,0],[]).meshes.map(m=>m.positions[0])).toEqual([[10,25,30],[14,20,30],[14,25,30]]);
  expect(context.copy).not.toHaveBeenCalled();
  context.select({});
  expect(computeInteractivePreview(s,[0,0,0],[]).meshes).toEqual([]);
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  expect(context.copy).not.toHaveBeenCalled();
  expect(context.report).toHaveBeenCalledWith("info",expect.stringMatching(/stale selection/));
});
