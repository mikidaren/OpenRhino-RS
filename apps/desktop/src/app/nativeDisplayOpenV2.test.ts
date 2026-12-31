import {expect,it,vi} from "vitest";
import {runNativeDisplayOpenV2} from "./nativeDisplayOpenV2";
import {kernelReadProjectionSupportsDeltaV2} from "./kernelReadProjectionV2";
const lease={documentId:"staged",revision:4};
const ids=Array.from({length:600},(_,i)=>`point-${i}`);
const reply=(op:string,result:object,revision=lease.revision)=>JSON.stringify({protocolVersion:2,ok:true,...lease,revision,result:{op,...result}});
const index=()=>reply("read_display_index",{undoDepth:1,redoDepth:0,roots:ids.map((entityId,i)=>({entityId,kind:"point",bounds:i===599?null:{min:[i,0,0],max:[i,0,0]}})),definitionMembers:[],rootBoundsFrame:"session_world_metres",definitionBoundsFrame:"definition_local_metres"});
const page=(entityIds:string[],rev=lease.revision)=>reply("read_display_page",{undoDepth:1,redoDepth:0,definitionViews:[],views:entityIds.map(id=>({entityId:id,display:{kind:"point",status:"ready",point:{x:Number(id.split("-")[1]),y:0,z:0}}}))},rev);

it("prioritizes wanted and unknown roots, only presents a complete visible view, finishes all exact rows before publishing the full candidate",async()=>{
  const requests:string[][]=[],presented:string[][]=[];let desired={key:{},ids:[ids[0],ids[1]]};
  const port=vi.fn(async(raw:string)=>{const r=JSON.parse(raw);if(r.op==="read_display_index")return index();requests.push(r.entityIds);return page(r.entityIds);});
  const close=vi.fn();let first=true;
  const driver={desired:()=>desired,cancelled:()=>false,fullFallback:()=>false,progress:vi.fn(),close,
    present:async(view:any)=>{presented.push(view.projection.pointCaches.map((c:any)=>c.entityId));if(first){first=false;desired={key:{},ids:[ids[500]]};}}};
  const result=await runNativeDisplayOpenV2(port,lease,.001,()=>true,{} as any,async()=>driver);
  expect(requests[0]).toEqual([ids[0],ids[1],ids[599]]);
  expect(requests[1]).toEqual([ids[500]]);expect(presented[0]).toEqual([ids[0],ids[1],ids[599]]);
  expect(presented[1]).toEqual([ids[500],ids[599]]);
  expect(result?.pointCaches?.map(c=>c.entityId)).toEqual(ids);expect(kernelReadProjectionSupportsDeltaV2(result!)).toBe(false);
  expect(close).toHaveBeenCalledTimes(1);expect(new Set(requests.flat()).size).toBe(ids.length);
});

it("never accepts a stale page or partial projection as full; normal full read fallback remains available",async()=>{
  const close=vi.fn(),present=vi.fn();
  const result=await runNativeDisplayOpenV2(async input=>{const r=JSON.parse(input);return r.op==="read_display_index"?index():page(r.entityIds,3);},lease,.001,()=>true,{} as any,
    async()=>({desired:()=>({key:{},ids:[ids[0]]}),cancelled:()=>false,fullFallback:()=>false,progress:vi.fn(),present,close}));
  expect(result).toBeUndefined();expect(present).not.toHaveBeenCalled();expect(close).toHaveBeenCalledOnce();
});

it("superseded stage retires before publishing any late page",async()=>{
  let current=true;const close=vi.fn(),present=vi.fn();
  await expect(runNativeDisplayOpenV2(async input=>{const r=JSON.parse(input);if(r.op==="read_display_index")return index();current=false;return page(r.entityIds);},lease,.001,()=>current,{} as any,
    async()=>({desired:()=>({key:{},ids:[ids[0]]}),cancelled:()=>false,fullFallback:()=>false,progress:vi.fn(),present,close}))).rejects.toThrow(/superseded/);
  expect(present).not.toHaveBeenCalled();expect(close).toHaveBeenCalledOnce();
});
