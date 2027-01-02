import {describe,expect,it,vi} from "vitest";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {createExactSelectionRetentionV2,type ExactSelectionRetentionTargetV2} from "./exactSelectionRetentionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {beginExactGumballV2} from "./exactGumballInteractionV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";
import type {GumballTransformDelta} from "../types/blueprint";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const cache:KernelRenderCacheV2={bodyId:"box",placement,positions:[[0,0,0],[2,0,0],[0,2,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2,0,2,1],triangleFaceIds:["face-a","other-face"],edges:[[0,0,0],[2,0,0]],edgeSegmentIds:["edge-a"]};
const face={body:"box",entity:{kind:"face",id:"face-a"}};
const edge={body:"box",entity:{kind:"edge",id:"edge-a"}};
const change={upserted:["box","curve"],removed:[],topology:{
  preserved:[{from:face,to:face},{from:edge,to:edge}],created:[],deleted:[],merged:[],split:[],
}};
const makeView=(revision:number):KernelReadProjectionV2=>({
  documentId:"retention-public-doc",revision,undoDepth:revision,redoDepth:0,unavailable:[],
  caches:[{...cache,triangleFaceIds:revision?["other-face","face-a"]:cache.triangleFaceIds,
    placement:{...placement,origin:{x:revision,y:0,z:0}}}],
  curveCaches:[{entityId:"curve",representation:"line",placement:{...placement,origin:{x:revision,y:0,z:0}},positions:[[0,0,0],[2,0,0]]}],
});
const delta:GumballTransformDelta={mode:"translate",translate:[1,0,0],rotateDeg:[0,0,0],scale:[1,1,1],pivot:[0,0,0]};

async function fixture(kind:"curve"|"mixed"|"face"="curve"){
  let revision=0,view:KernelReadProjectionV2|undefined,lease:ExactAuthoringLeaseV2|undefined, binding:ReturnType<typeof bindKernelViewportV2>;
  let fault:"rejected"|"unchanged"|"read"|undefined;let writes=0;
  const picks=createExactInteractionSelectionV2(),retention=createExactSelectionRetentionV2(picks,()=>view);
  function roots(target:ExactSelectionRetentionTargetV2){
    binding=bindKernelViewportV2(view!,()=>lease);
    const bodies=target.roots.bodies.map(id=>binding.resolveBody(view!.caches.find(c=>c.bodyId===id)!)!);
    const curves=target.roots.curves.map(entityId=>{
      const pick=Object.freeze({...lease!,kind:"curve" as const,entityId});
      const cache=view!.curveCaches!.find(c=>c.entityId===entityId);
      expect(binding.mintCurveAuthority(pick,()=>!!cache&&view!.curveCaches!.includes(cache))).toBe(true);
      return pick;
    });
    const subObjects=target.subObjects.map(p=>{
      const cache=view!.caches.find(c=>c.bodyId===p.bodyId)!;
      return binding.resolve(cache,p.kind,(p.kind==="face"?cache.triangleFaceIds:cache.edgeSegmentIds).indexOf(p.id))!;
    });
    return {bodies,curves,points:[],subObjects};
  }
  const observed=vi.fn();
  const controller=createExactAuthoringV2({
    documentId:"retention-public-doc",chordTolerance:.001,
    client:{async send(input):Promise<KernelSessionV2TransportReceipt>{
      const {op,command,mutationReceiptId}=JSON.parse(input);
      const frame=(result:unknown)=>({kind:"reply" as const,output:JSON.stringify({protocolVersion:2,documentId:"retention-public-doc",ok:true,revision,result})});
      if(op==="open")return frame({op});
      if(op==="read"){
        if(fault==="read"&&revision)return {kind:"transportError",code:"invalidReply",uncertain:true};
        return frame({op,projection:makeView(revision)});
      }
      if(op==="execute"){
        writes++;
        if(fault==="rejected")return {kind:"reply",output:JSON.stringify({protocolVersion:2,documentId:"retention-public-doc",revision,ok:false,error:{code:"invalidParameter",message:"native refused"}})};
        const base_revision=revision;
        if(fault==="unchanged")return frame({op,reply:{base_revision,revision,output:{kind:"unchanged"}}});
        revision++;
        if(mutationReceiptId&&command.type==="transform_batch"){
          const mutationReceipt={id:mutationReceiptId,kind:command.type,revision,topology:"on_demand"};
          return frame({op,mutationReceipt,reply:{base_revision,revision,
            output:{kind:"edited",change:{upserted:["box","curve"],removed:[]}}}});
        }
        return frame({op,reply:{base_revision,revision,output:{kind:"edited",change}}});
      }
      throw Error("unexpected RPC "+op);
    }},
    project(reply){return (reply as {result:{projection:KernelReadProjectionV2}}).result.projection;},
    publish(projection,authority){view=projection;lease=authority;return true;},
    onCommitted(edit){observed(edit);retention.accept(edit);retention.apply(edit.projection,roots);},
  });
  expect(await controller.open()).toMatchObject({kind:"published",revision:0});
  binding=bindKernelViewportV2(view!,()=>lease);
  if(kind==="face")picks.body(view!,{intent:"subObject",pick:binding.resolve(view!.caches[0],"face",0)!});
  else{
    const curve=Object.freeze({...lease!,kind:"curve" as const,entityId:"curve"});
    expect(binding.mintCurveAuthority(curve,()=>view!.curveCaches![0].entityId==="curve")).toBe(true);
    if(kind==="mixed")picks.marquee(view!,{bodies:[binding.resolveBody(view!.caches[0])!],curves:[curve]},"replace");
    else picks.curve(view!,curve);
  }
  const initial=picks.get();
  const selection=()=>resolveExactBatchSelectionV2(picks.get(),binding);
  async function gesture(d:GumballTransformDelta){
    const selected=selection();
    expect(selected?.targets.map(t=>t.id)).toEqual(kind==="mixed"?["box","curve"]:["curve"]);
    let pending:ReturnType<typeof controller.execute>|undefined;
    const commit=beginExactGumballV2(selected!,view!,()=>picks.get().view===view,command=>{const retire=retention.arm();pending=controller.execute(lease!,command).then(result=>{if(result.kind!=="published")retire();return result;});},vi.fn());
    expect(commit?.(d)).toBe(true);
    return await pending!;
  }
  return {gesture,controller,picks,initial,selection,observed,retention,binding:()=>binding,writes:()=>writes,view:()=>view!,lease:()=>lease!,fault:(f:typeof fault)=>{fault=f;}};
}

describe("ordinary exact edit selection retention",()=>{
  it("remints the same real curve after Move, Rotate, and Scale without reselecting",async()=>{
    const f=await fixture();
    expect(await f.gesture(delta)).toMatchObject({kind:"published",revision:1});
    expect(f.selection()?.targets.map(t=>t.id)).toEqual(["curve"]);
    expect(f.binding().ownsCurve(f.initial.curve!)).toBe(false);
    expect(await f.gesture({...delta,mode:"rotate",translate:[0,0,0],rotateDeg:[0,0,45]})).toMatchObject({kind:"published",revision:2});
    expect(await f.gesture({...delta,mode:"scale",translate:[0,0,0],scale:[2,2,2]})).toMatchObject({kind:"published",revision:3});
    expect(f.writes()).toBe(3);expect(f.selection()?.targets.map(t=>t.id)).toEqual(["curve"]);expect(f.picks.get().curve?.revision).toBe(3);
    expect(f.observed).toHaveBeenCalledTimes(3);
  });
  it("preserves selected mixed roots and forwards actual native lineage, not prior proof objects",async()=>{
    const f=await fixture("mixed");
    expect(await f.gesture(delta)).toMatchObject({kind:"published",revision:1});
    expect(f.observed).toHaveBeenCalledWith({lease:{documentId:"retention-public-doc",revision:1},projection:f.view(),change});
    expect(f.selection()?.targets.map(t=>t.id)).toEqual(["box","curve"]);
    expect(f.binding().bodyEditSelection(f.initial.group!.bodies[0])).toBeUndefined();
    expect(f.binding().ownsCurve(f.initial.group!.curves[0])).toBe(false);
  });
  it("retains the actual preserved face ID despite changed tessellation ordinal",async()=>{
    const f=await fixture("face");f.retention.arm();
    expect(await f.controller.execute(f.lease(),{type:"push_pull",target:{body:"box",face:"face-a"},signed_distance:1})).toMatchObject({kind:"published",revision:1});
    expect(f.picks.get().body?.intent).toBe("subObject");
    expect(f.picks.get().body?.pick).toMatchObject({id:"face-a",revision:1});
    expect(f.binding().faceEditSelection([f.initial.body!.pick])).toBeUndefined();
  });
  it("remints selected native face identities after a certified compact root transform",async()=>{
    const f=await fixture("face");f.retention.arm();
    const targets=[{kind:"entity",id:"box"},...Array.from({length:255},(_,i)=>({kind:"entity",id:`other-${i}`}))];
    expect(await f.controller.execute(f.lease(),{type:"transform_batch",targets,
      transform:{kind:"move",world_displacement:{x:1,y:0,z:0}}})).toMatchObject({kind:"published",revision:1});
    const committed=f.observed.mock.calls[0]?.[0];
    expect(committed.change.rootTopologyIdsPreserved).toBe(true);
    expect(committed.change.topology).toBeUndefined();
    expect(f.picks.get().body?.intent).toBe("subObject");
    expect(f.picks.get().body?.pick).toMatchObject({id:"face-a",revision:1});
    expect(f.binding().faceEditSelection([f.initial.body!.pick])).toBeUndefined();
  });
  it.each(["rejected","unchanged","read"] as const)("does not announce a published edit for %s",async fault=>{
    const f=await fixture();f.fault(fault);const result=await f.gesture(delta);
    expect(result.kind).toBe(fault==="read"?"quarantined":fault);expect(f.observed).not.toHaveBeenCalled();
    if(fault!=="read")expect(f.picks.get()).toBe(f.initial);
  });
  it("does not resurrect an older ticket when the user clears selection",async()=>{
    const f=await fixture();f.retention.arm();f.picks.clear();
    expect(await f.controller.execute(f.lease(),{type:"transform_batch",targets:[{kind:"entity",id:"curve"}],transform:{kind:"move",world_displacement:{x:1,y:0,z:0}}})).toMatchObject({kind:"published"});
    expect(f.picks.get()).toEqual({});
  });
});
