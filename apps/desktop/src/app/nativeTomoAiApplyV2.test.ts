import { describe, expect, it, vi } from "vitest";
import {createKernelSessionV2Client} from "../api/kernelSessionV2";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";

function setup(){
  const id="native-incarnation";let revision=0,held=false;
  let published:ExactAuthoringLeaseV2|undefined;
  const envelope=(op:string,base?:number)=>({protocolVersion:2,documentId:id,ok:true,revision,result:{op,
    ...(base===undefined?{}:{reply:{base_revision:base,revision,output:{kind:"edited",change:{upserted:["native-body"],removed:[]}}}})}});
  const invokeNative=vi.fn(async(_command:string,{request}:{request:string})=>{
    const r=JSON.parse(request);
    if(r.op==="execute"){const base=revision++;return JSON.stringify(envelope(r.op,base));}
    return JSON.stringify(envelope(r.op));
  });
  const invokeTomoAiApply=vi.fn(async(_command:string,request:{id:string;source:ExactAuthoringLeaseV2})=>{
    expect(held).toBe(true);
    const base=revision++;
    return {id:request.id,state:"completed",documentId:id,nativeRevision:revision,kernelReply:envelope("execute",base)};
  });
  const client=createKernelSessionV2Client({native:true,invokeNative,invokeTomoAiApply});
  const onCommitted=vi.fn();
  const controller=createExactAuthoringV2({documentId:id,chordTolerance:.001,client,
    project:(_raw,lease)=>lease,publish:(projection)=>{published=projection;return true;},
    leaseOwner:{current:()=>published,holdAuthoring:()=>{held=true;return true;},releaseAuthoring:()=>{held=false;}},
    onCommitted});
  return {controller,client,invokeNative,invokeTomoAiApply,onCommitted,published:()=>published};
}
describe("TOMOAI native apply transport publication",()=>{
  it("publishes the actual correlated commit and reads the advanced lease before native Undo",async()=>{
    const t=setup();await t.controller.open();
    const old=t.published()!;
    expect(await t.controller.applyTomoAi(old,"run-1",[])).toMatchObject({kind:"published",revision:1});
    expect(t.published()?.revision).toBe(1);
    expect(t.onCommitted).toHaveBeenCalledTimes(1);
    expect(t.invokeTomoAiApply).toHaveBeenCalledWith("tomoai_desktop_apply",{id:"run-1",source:{...old,selectionIds:[]}});
    expect(t.invokeNative.mock.calls.map(call=>JSON.parse(call[1].request).op)).toEqual(["open","read","read"]);
    expect(await t.controller.applyTomoAi(old,"run-1",[])).toMatchObject({kind:"rejected",code:"staleRevision"});
    expect(t.invokeTomoAiApply).toHaveBeenCalledTimes(1);
    expect(await t.controller.execute(t.published()!,{type:"undo"})).toMatchObject({kind:"published",revision:2});
  });
  it("does not publish a fabricated or mismatched commit",async()=>{
    const t=setup();await t.controller.open();
    t.invokeTomoAiApply.mockResolvedValueOnce({id:"other",state:"completed",documentId:"wrong",nativeRevision:1,kernelReply:{} as never});
    expect(await t.controller.applyTomoAi(t.published()!,"run-1",[])).toMatchObject({kind:"quarantined",write:"unknown"});
    expect(t.published()?.revision).toBe(0);
    expect(t.onCommitted).not.toHaveBeenCalled();
  });
  it("preserves the selected source versions through the same native commit path",async()=>{
    const t=setup();await t.controller.open();
    const source={...t.published()!,selectionVersion:7,planeVersion:12,selectionIds:["one-loose"]};
    expect(await t.controller.applyTomoAi(source,"selected-run",source.selectionIds)).toMatchObject({kind:"published",revision:1});
    expect(t.invokeTomoAiApply).toHaveBeenCalledWith("tomoai_desktop_apply",{id:"selected-run",source});
  });
});
