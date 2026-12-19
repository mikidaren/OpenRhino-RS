import {expect,it,vi} from "vitest";
import {createExactCurveEditPickToolV2} from "./exactCurveEditPickToolV2";
import type {ExactEditAuthorityV2} from "./exactEditV2";
const chart={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const hit=(entityId:string,revision=4)=>({kind:"curve" as const,entityId,documentId:"d",revision});
const make=()=>{
  let state:ExactEditAuthorityV2={documentId:"d",revision:4,entities:new Map([
    ["one",{kind:"curve"}],["two",{kind:"curve"}],["three",{kind:"curve"}],
  ])};
  const execute=vi.fn(async()=>({kind:"published"})),report=vi.fn();
  const tool=createExactCurveEditPickToolV2({authority:()=>state,mintId:()=>"joined",execute,report});
  return {tool,execute,report,advance:()=>{state={...state,revision:5};}};
};
it("joins ordered viewport picks only when Enter confirms the set",async()=>{
  const f=make();expect(f.tool.start("JoinCurves","","m",chart)).toBe(true);
  await f.tool.pick(hit("two"));await f.tool.pick(hit("one"));await f.tool.pick(hit("two"));
  expect(f.execute).not.toHaveBeenCalled();
  expect(await f.tool.finish()).toBe(true);
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},{type:"curve_edit",edits:[{
    operation:"join_curves",pieces:["two","one"],result:"joined",chart,closed:false,
  }]});
});
it("does not submit after a revision change or Esc",async()=>{
  const f=make();f.tool.start("Chamfer2D","First=5mm Second=10mm","m",chart);
  await f.tool.pick(hit("one"));f.advance();await f.tool.pick(hit("two",5));
  expect(f.execute).not.toHaveBeenCalled();
  f.tool.start("JoinCurves","","m",chart);await f.tool.pick(hit("one",5));await f.tool.pick(hit("two",5));
  expect(f.tool.cancel()).toBe(true);expect(await f.tool.finish()).toBe(false);
  expect(f.execute).not.toHaveBeenCalled();
});
