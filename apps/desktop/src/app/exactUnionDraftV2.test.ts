import {describe,it,expect,vi} from "vitest";
import {createExactUnionDraftV2,type ExactUnionRequestV2} from "./exactUnionDraftV2";
import type {ExactUnionReplacementV2} from "../viewport/exactUnionReplacementSceneV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
const lease={documentId:"doc",revision:3},operands=["a","b","c"];
const token={...lease,owner:"native",generation:1,outputs:[{id:"a",kind:"body" as const}],unionOperands:operands};
const projection={...lease,caches:[],unavailable:[]} as unknown as KernelReadProjectionV2;
function fix(){
  let live=true,overlay:ExactUnionReplacementV2|undefined;
  const controller={previewUnionReplacement:vi.fn(async()=>({kind:"preview" as const,revision:3,lease:token,projection})),markPreviewUnionReplacementRendered:vi.fn(()=>true),
    commitPreviewUnionReplacement:vi.fn(async()=>({kind:"published" as const,revision:4})),cancelPreviewOutputs:vi.fn(async()=>({kind:"unchanged" as const,revision:3}))};
  const req:ExactUnionRequestV2={controller,lease,operands,current:()=>live};
  const report=vi.fn(),tool=createExactUnionDraftV2(v=>{overlay=v;},report);
  return {req,tool,controller,report,get:()=>overlay,expire(){live=false;},ack(){overlay?.rendered(["a"],operands,projection,()=>true);}};
}
describe("native union draft interaction",()=>{
  it("never queues early Enter; commits exactly once only on a later confirmation",async()=>{
    const f=fix();f.tool.stage(f.req);f.tool.enter();await f.tool.settled();
    f.tool.enter();f.ack();await f.tool.settled();expect(f.controller.commitPreviewUnionReplacement).not.toHaveBeenCalled();
    f.tool.enter();f.tool.enter();await f.tool.settled();expect(f.controller.commitPreviewUnionReplacement).toHaveBeenCalledTimes(1);
    expect(f.get()).toBeUndefined();
  });
  it.each(["selection","mask","cancel"] as const)("retires a painted preview on %s",async(reason)=>{
    const f=fix();f.tool.stage(f.req);await f.tool.settled();f.ack();const old=f.get()!;
    if(reason==="selection"){f.expire();f.tool.invalidate();}else if(reason==="mask")old.retired();else f.tool.cancel();
    old.rendered(["a"],operands,projection,()=>true);f.tool.enter();await f.tool.settled();
    expect(f.get()).toBeUndefined();expect(f.controller.cancelPreviewOutputs).toHaveBeenCalledTimes(1);expect(f.controller.commitPreviewUnionReplacement).not.toHaveBeenCalled();
  });
  it("rejects partial painter ACKs without advancing",async()=>{
    const f=fix();f.controller.markPreviewUnionReplacementRendered.mockReturnValue(false);
    f.tool.stage(f.req);await f.tool.settled();f.ack();f.tool.enter();await f.tool.settled();
    expect(f.controller.commitPreviewUnionReplacement).not.toHaveBeenCalled();
  });
  it("surfaces native refusal; no second execution port",async()=>{
    const f=fix();const req={...f.req,controller:{...f.controller,previewUnionReplacement:vi.fn(async()=>({kind:"rejected" as const,code:"unsupported",message:"disconnected solid"}))}};
    f.tool.stage(req);await f.tool.settled();expect(f.get()).toBeUndefined();
    expect(f.report).toHaveBeenCalledWith("error","BooleanUnion: disconnected solid");expect(f.tool.enter()).toBe(false);
  });
});
