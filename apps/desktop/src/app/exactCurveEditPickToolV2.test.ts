import {expect,it,vi} from "vitest";
import {createExactCurveEditPickToolV2} from "./exactCurveEditPickToolV2";
import {repeatCommand} from "./commands/dispatch/repeatCommand";
import {resolveCommandInput} from "../rhino/commands";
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

it("gives pending JoinCurves confirmation priority over repeating the last command",async()=>{
  const f=make(),last=resolveCommandInput("JoinCurves",undefined,{authority:"exactV2"})!;
  const repeated=vi.fn(async()=>{}),ignore=()=>{},no=()=>false;
  // Same repeat router as the workbench; pending multi-click confirmation is
  // explicit, and a legacy single-pick tool must not acquire this behaviour.
  const confirm=()=>{if(!f.tool.awaitingConfirmation?.())return false;void f.tool.finish();return true;};
  const enter=()=>repeatCommand({finishFeature:confirm,creasePending:no,finishSubd:no,pendingCommand:()=>null,
    interactive:()=>null,finishInteractive:ignore,promptOpen:no,last:()=>last,markRepeating:ignore,issue:repeated,log:ignore});
  f.tool.start("JoinCurves","","m",chart);await f.tool.pick(hit("one"));enter();
  expect(repeated).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  expect(f.report).toHaveBeenLastCalledWith("info","Exact JoinCurves: select at least two curves in order.");
  await f.tool.pick(hit("two"));enter();await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledTimes(1));
  expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},{type:"curve_edit",edits:[{operation:"join_curves",pieces:["one","two"],result:"joined",chart,closed:false}]});
  expect(f.tool.awaitingConfirmation()).toBe(false);
});
it("only JoinCurves owns a set confirmation, and stale or cancelled picks cannot write",async()=>{
  const f=make();f.tool.start("Offset2D","Distance=1m","m",chart);expect(f.tool.awaitingConfirmation?.()).toBe(false);
  f.tool.start("JoinCurves","","m",chart);await f.tool.pick(hit("one"));await f.tool.pick(hit("two"));
  expect(f.tool.awaitingConfirmation()).toBe(true);f.advance();expect(await f.tool.finish()).toBe(true);expect(f.execute).not.toHaveBeenCalled();expect(f.tool.awaitingConfirmation()).toBe(false);
  f.tool.start("JoinCurves","Closed=invalid","m",chart);await f.tool.pick(hit("one",5));await f.tool.pick(hit("two",5));
  expect(await f.tool.finish()).toBe(true);expect(f.execute).not.toHaveBeenCalled();
  f.tool.start("JoinCurves","","m",chart);await f.tool.pick(hit("one",5));f.tool.cancel();expect(f.tool.awaitingConfirmation()).toBe(false);expect(await f.tool.finish()).toBe(false);expect(f.execute).not.toHaveBeenCalled();
});

it.each([["Offset2D","Distance=1m"],["Trim2D","From=0 To=0.5"]])(
  "%s hovers native geometry without writing and clicks the identical preview command",async(name,raw)=>{
    const lease={documentId:"d",revision:4},entities=new Map([["one",{kind:"curve" as const}]]);
    const ghost={lease,bodies:[],curves:[],points:[]};
    const peek=vi.fn(async()=>ghost),paint=vi.fn(),execute=vi.fn(async()=>({kind:"published"}));
    const tool=createExactCurveEditPickToolV2({authority:()=>({...lease,entities}),mintId:()=>"output",peek,paint,execute,report:vi.fn()});
    tool.start(name,raw,"m",chart);expect(tool.hovering()).toBe(true);
    tool.hover(hit("one"));await vi.waitFor(()=>expect(paint).toHaveBeenLastCalledWith(ghost));
    expect(execute).not.toHaveBeenCalled();
    await tool.pick(hit("one"));expect(execute.mock.calls).toEqual(peek.mock.calls);
    expect(paint).toHaveBeenLastCalledWith(undefined);
  });
it("previews the specialist corner on the second pick and allows Enter or Escape",async()=>{
  const lease={documentId:"d",revision:4},entities=new Map([["one",{kind:"curve" as const}],["two",{kind:"curve" as const}]]);
  const ghost={lease,bodies:[],curves:[],points:[]},peek=vi.fn(async()=>ghost),paint=vi.fn(),execute=vi.fn(async()=>({kind:"published"}));
  const tool=createExactCurveEditPickToolV2({authority:()=>({...lease,entities}),mintId:()=>"output",peek,paint,execute,report:vi.fn()});
  tool.start("Chamfer2D","First=1m Second=2m","m",chart);await tool.pick(hit("one"));await tool.pick(hit("two"));
  expect(paint).toHaveBeenLastCalledWith(ghost);expect(execute).not.toHaveBeenCalled();
  expect(tool.awaitingConfirmation()).toBe(true);
  tool.cancel();expect(paint).toHaveBeenLastCalledWith(undefined);
  tool.start("Chamfer2D","First=1m Second=2m","m",chart);await tool.pick(hit("one"));await tool.pick(hit("two"));await tool.finish();
  expect(execute.mock.calls).toEqual([peek.mock.calls[1]]);
});
