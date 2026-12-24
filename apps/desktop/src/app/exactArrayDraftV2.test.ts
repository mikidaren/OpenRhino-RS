import {expect,it,vi} from "vitest";
import {createExactArrayDraftV2,type ExactArrayRequestV2} from "./exactArrayDraftV2";
import type {ExactOutputsPreviewV2} from "../viewport/exactOutputsPreviewSceneV2";

const before={documentId:"scene",revision:1};
const outputs=[{id:"a",kind:"body" as const},{id:"b",kind:"curve" as const}];
const token={...before,owner:"array",generation:1,outputs};
const projection={...before,caches:[],curveCaches:[],unavailable:[],undoDepth:1,redoDepth:0};
const step=async()=>{for(let i=0;i<8;i++)await Promise.resolve();};
function setup(){
  let view:ExactOutputsPreviewV2|undefined,live=true;
  const controller={
    previewOutputs:vi.fn(async()=>({kind:"preview" as const,lease:token,projection,revision:1})),
    markPreviewOutputsRendered:vi.fn((_l,_t,ids:readonly string[])=>ids.length===2),
    cancelPreviewOutputs:vi.fn(async()=>({kind:"unchanged" as const,revision:1})),
    commitPreviewOutputs:vi.fn(async()=>({kind:"published" as const,revision:2})),
  };
  const report=vi.fn();
  const broker=createExactArrayDraftV2(next=>view=next,report);
  const request:ExactArrayRequestV2={name:"ArrayLinear",lease:before,outputs,command:{type:"array_batch"},
    controller,owner:"array",current:()=>live};
  return {broker,report,controller,request,view:()=>view,stale:()=>live=false};
}

it("stages before confirmation and consumes one actual full-output acknowledgement",async()=>{
  const t=setup();t.broker.stage(t.request);await step();
  expect(t.view()).toBeDefined();expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
  t.broker.confirm(t.request);
  t.view()?.rendered(["a"],projection);
  await step();
  expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
  t.view()?.rendered(["a","b"],projection);
  await step();
  expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
  t.broker.confirm(t.request);await step();
  expect(t.controller.commitPreviewOutputs).toHaveBeenCalledTimes(1);expect(t.view()).toBeUndefined();
  expect(t.report).toHaveBeenCalledWith("result",expect.stringContaining("One Undo"));
});

it("waits for confirmation when all outputs have already drawn",async()=>{
  const t=setup();t.broker.stage(t.request);await step();
  t.view()?.rendered(["a","b"],projection);await step();
  expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
  t.broker.confirm(t.request);await step();
  expect(t.controller.commitPreviewOutputs).toHaveBeenCalledTimes(1);
});

it("withdraws a stale overlay and retires the native lease without committing",async()=>{
  const t=setup();t.broker.confirm(t.request);await step();
  const overlay=t.view();t.stale();t.broker.invalidate();
  overlay?.rendered(["a","b"],projection);await step();
  expect(t.view()).toBeUndefined();expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
  expect(t.controller.cancelPreviewOutputs).toHaveBeenCalledWith(before,token);
});

it("does not retry through any non-preview path if native staging refuses",async()=>{
  const t=setup();
  t.controller.previewOutputs.mockRejectedValueOnce(Error("host stopped"));
  t.broker.confirm(t.request);await step();
  expect(t.view()).toBeUndefined();
  expect(t.controller.commitPreviewOutputs).not.toHaveBeenCalled();
  expect(t.report).toHaveBeenCalledWith("error",expect.stringContaining("preview"));
});
