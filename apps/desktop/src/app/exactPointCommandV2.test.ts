import {expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {startExactPointCommandV2,type ExactPointDefinitionV2} from "./exactPointCommandV2";

const start:ExactPointDefinitionV2["start"]=()=>({
  prompt:"First point?",points:[],
  step(first){
    if(first.kind!=="point")return {error:"Pick the first point."};
    return {prompt:"Second point?",points:[first.point],canFinish:true,
      preview:p=>({curves:[],markers:[],meshes:[],guideLines:[{from:first.point,to:p}]}),
      step(input){return input.kind==="text"&&input.cursor
        ?{command:{type:"example",first:first.point,second:input.cursor}}
        :input.kind==="point"?{command:{type:"example",first:first.point,second:input.point}}
        :{error:"Pick the second point."};},
    };
  },
});
function fixture(defer=false) {
  let mode:InteractiveSessionState|null=null;
  let current=true;
  const lease={documentId:"free",revision:defer?0:4};
  const execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}};
  let active=defer?undefined:owner;
  let opened=()=>{};
  const pending=defer?new Promise<typeof owner>(resolve=>{opened=()=>{active=owner;resolve(owner);};}):Promise.resolve(owner);
  const operation={active:()=>active,current:()=>active?lease:undefined,ensure:()=>pending};
  const log=vi.fn();
  const setSession=(value:InteractiveSessionState|null)=>{mode=value;};
  startExactPointCommandV2({start},{
    context:{id:"fixture",plane:WORLD_TOP_CPLANE,units:"m"},raw:"",name:"Test",
    operation:operation as never,eligible:()=>true,current:()=>current,session:()=>mode,setSession,log,
  });
  return {execute,log,lease,mode:()=>mode!,cancel:()=>setSession(null),retire:()=>{current=false;},opened};
}
it("keeps hover and retired callbacks read-only, then executes once under the immutable lease",async()=>{
  const f=fixture(),first=f.mode().exactCurveConstruction!;
  first.point([1,2,0]);
  const second=f.mode().exactCurveConstruction!;
  expect(second.preview([6,7,0])?.guideLines).toEqual([{from:[1,2,0],to:[6,7,0]}]);
  first.point([9,9,9]);
  second.finish?.();
  expect(f.execute).not.toHaveBeenCalled();
  second.text("10m",[6,7,0]);
  second.point([8,8,0]);
  await Promise.resolve();
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith(f.lease,{type:"example",first:[1,2,0],second:[6,7,0]});
  expect(f.mode()).toBeNull();
});
it("retires pending activation upon Escape or document replacement",async()=>{
  for(const key of ["cancel","retire"] as const){
    const f=fixture(true);
    f.mode().exactCurveConstruction!.point([1,2,0]);
    f.mode().exactCurveConstruction!.point([4,7,0]);
    f[key]();
    f.opened();
    await Promise.resolve();
    expect(f.execute).not.toHaveBeenCalled();
  }
});

it("invalid hover removes only the cursor-dependent preview, preserving accepted points and command identity",()=>{
  const f=fixture();f.mode().exactCurveConstruction!.point([1,2,0]);
  const mode=f.mode(),capture=mode.exactCurveConstruction!;
  expect(capture.preview([4,5,0])?.guideLines).toHaveLength(1);
  capture.hoverInvalid?.();
  expect(f.mode()).toBe(mode);
  expect(capture.preview([4,5,0])).toEqual({curves:[],meshes:[],markers:[[1,2,0]],guideLines:[]});
  capture.hover?.([6,7,0]);
  expect(capture.preview([6,7,0])?.guideLines).toHaveLength(1);
  expect(f.execute).not.toHaveBeenCalled();
});
