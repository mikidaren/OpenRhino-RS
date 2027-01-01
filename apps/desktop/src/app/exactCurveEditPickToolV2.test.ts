import {expect,it,vi} from "vitest";
import {createExactCurveEditPickToolV2} from "./exactCurveEditPickToolV2";
import {repeatCommand} from "./commands/dispatch/repeatCommand";
import {resolveCommandInput} from "../rhino/commands";
import type {ExactEditAuthorityV2} from "./exactEditV2";
import type {M2Command,M2Ghost} from "./m2ToolPortsV2";
import type {PreviewFrameV2} from "./splitResultPreviewV2";

const chart={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const hit=(entityId:string,revision=4)=>({kind:"curve" as const,entityId,documentId:"d",revision});
const tick=()=>new Promise<void>(resolve=>setTimeout(resolve,0));
function make({pre=[],available=[],autoDraw=false}:{pre?:string[];available?:string[];autoDraw?:boolean}={}){
  const lease={documentId:"d",revision:4};
  let state:ExactEditAuthorityV2={...lease,entities:new Map([
    ["one",{kind:"curve"}],["two",{kind:"curve"}],["three",{kind:"curve"}],
    ...available.map(id=>[id,{kind:"curve" as const}] as const),
  ])};
  const execute=vi.fn(async(_l:typeof lease,_c:M2Command)=>({kind:"published"})),report=vi.fn();
  const peek=vi.fn(async(l:typeof lease,cmd:M2Command):Promise<M2Ghost|undefined>=>{
    const edit=(cmd.edits as Record<string,unknown>[])[0];
    // Detached projection receipt, including a real-shaped drawable. The command
    // and order are checked again against the real worker in the Chromium proof.
    const entityId=String(edit.curve??edit.connector??edit.result);
    const placement=chart;
    const curve:M2Ghost["curves"][number]=edit.operation==="offset_2d"
      ?{entityId,placement,representation:"line",positions:[[0,1,0],[6,1,0]]}
      :edit.operation==="trim_2d"?{entityId,placement,representation:"line",positions:[[0,0,0],[3,0,0]]}
      :{entityId,placement,representation:"nurbs_polyline",positions:[[0,0,0],[6,0,0],[6,4,0]]};
    return {lease:l,bodies:[],curves:[curve],points:[]};
  });
  const paint=vi.fn((g:(M2Ghost&PreviewFrameV2)|undefined)=>{if(autoDraw)g?.rendered?.();});
  const setPicking=vi.fn();
  const tool=createExactCurveEditPickToolV2({authority:()=>state,selected:()=>pre.map(id=>hit(id)),mintId:()=>"result",execute,report,peek,paint,setPicking});
  return {tool,execute,report,peek,paint,setPicking,frame:()=>paint.mock.lastCall?.[0],advance:()=>{state={...state,revision:5};}};
}
it.each([257,1024])("keeps a complete %i-curve preselection through one Enter",async(count)=>{
  const ids=Array.from({length:count},(_,i)=>`line-${i}`),f=make({pre:ids,available:ids,autoDraw:true});
  expect(f.tool.start("JoinCurves","","m",chart)).toBe(true);
  await tick();await f.tool.finish();
  expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},{type:"curve_edit",edits:[{
    operation:"join_curves",pieces:ids,result:"result",chart,closed:false,
  }]}]]);
});
it("reports the display capacity rather than silently discarding oversized preselection",async()=>{
  const ids=Array.from({length:32769},(_,i)=>`line-${i}`),f=make({pre:ids,available:ids,autoDraw:true});
  expect(f.tool.start("JoinCurves","","m",chart)).toBe(true);
  expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("32768 straight segments"));
  expect(f.tool.active()).toBe(false);
  expect(await f.tool.finish()).toBe(false);
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.setPicking.mock.calls).toEqual([[true],[false]]);
});
it("joins ordered post-selected curves only after Enter and a final visible draw",async()=>{
  const f=make();
  expect(f.tool.start("JoinCurves","","m",chart)).toBe(true);
  await f.tool.pick(hit("two"));await f.tool.pick(hit("one"));await f.tool.pick(hit("two"));
  const accepted=f.tool.finish();await tick();
  expect(f.execute).not.toHaveBeenCalled();
  f.frame()!.rendered!();await accepted;
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},{type:"curve_edit",edits:[{
    operation:"join_curves",pieces:["two","one"],result:"result",chart,closed:false,
  }]});
  expect(f.peek).toHaveBeenCalledOnce();
});

it("keeps ordered JoinCurves picks authoritative until visible acceptance or cancellation",async()=>{
  const f=make();
  f.tool.start("JoinCurves","","m",chart);
  expect(f.setPicking).toHaveBeenLastCalledWith(true);
  await f.tool.pick(hit("one"));await f.tool.pick(hit("two"));
  const accepted=f.tool.finish();await tick();
  expect(f.setPicking).toHaveBeenLastCalledWith(true);
  expect(f.execute).not.toHaveBeenCalled();
  f.frame()!.rendered!();await accepted;
  expect(f.setPicking.mock.calls).toEqual([[true],[false]]);
  expect(f.execute).toHaveBeenCalledOnce();
  f.tool.start("JoinCurves","","m",chart);await f.tool.pick(hit("three"));
  f.tool.cancel();expect(f.setPicking.mock.calls).toEqual([[true],[false],[true],[false]]);
  expect(f.execute).toHaveBeenCalledOnce();
});

it("preselected JoinCurves reuses its already visible preview for one Enter",async()=>{
  const f=make({pre:["one","two"],autoDraw:true});
  f.tool.start("JoinCurves","","m",chart);await tick();
  expect(f.frame()?.curves[0].entityId).toBe("result");
  await f.tool.finish();
  expect(f.execute.mock.calls).toEqual(f.peek.mock.calls);
  expect(f.peek).toHaveBeenCalledOnce();
});

it("JoinCurves commits its native result on the original Enter after an offscreen frame opportunity",async()=>{
  const f=make({pre:["one","two"]});
  f.tool.start("JoinCurves","","m",chart);
  const accepted=f.tool.finish();await tick();
  expect(f.execute).not.toHaveBeenCalled();
  f.frame()!.frameUnavailable!();
  expect(await accepted).toBe(true);
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute.mock.calls).toEqual(f.peek.mock.calls);
  expect(f.report.mock.calls.some(([,message])=>message.includes("bring the preview into view"))).toBe(false);
});

it("Escape retires a staged offscreen JoinCurves candidate before it can write",async()=>{
  const f=make({pre:["one","two"]});
  f.tool.start("JoinCurves","","m",chart);
  const accepted=f.tool.finish();await tick();
  const frame=f.frame()!;
  f.tool.cancel();
  frame.frameUnavailable!();
  await accepted;
  expect(f.execute).not.toHaveBeenCalled();
});

it("gives pending JoinCurves confirmation priority over repeating the last command",async()=>{
  const f=make({autoDraw:true}),last=resolveCommandInput("JoinCurves",undefined,{authority:"exactV2"})!;
  const repeated=vi.fn(async()=>{}),ignore=()=>{},no=()=>false;
  const confirm=()=>{if(!f.tool.awaitingConfirmation())return false;void f.tool.finish();return true;};
  const enter=()=>repeatCommand({finishFeature:confirm,creasePending:no,finishSubd:no,pendingCommand:()=>null,
    interactive:()=>null,finishInteractive:ignore,promptOpen:no,last:()=>last,markRepeating:ignore,issue:repeated,log:ignore});
  f.tool.start("JoinCurves","","m",chart);await f.tool.pick(hit("one"));enter();
  expect(repeated).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  expect(f.report).toHaveBeenLastCalledWith("info","Exact JoinCurves: select at least two curves in order.");
  await f.tool.pick(hit("two"));enter();await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
  expect(f.execute.mock.calls).toEqual(f.peek.mock.calls);
  expect(f.tool.awaitingConfirmation()).toBe(false);
});

it.each([["Offset2D","Distance=1m","offset_2d"],["Trim2D","From=0 To=0.5","trim_2d"]])(
  "%s commits the already visible native hover on the same click, without restaging",async(name,raw,op)=>{
    const f=make({autoDraw:true});
    f.tool.start(name,raw,"m",chart);expect(f.tool.hovering()).toBe(true);
    f.tool.hover(hit("one"));await tick();
    expect(f.frame()?.curves[0].positions).toHaveLength(2);expect(f.execute).not.toHaveBeenCalled();
    await f.tool.pick(hit("one"));expect(f.execute.mock.calls).toEqual(f.peek.mock.calls);
    expect(f.execute.mock.lastCall?.[1]).toMatchObject({edits:[{operation:op}]});
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });

it.each([["Chamfer2D","First=1000 Second=2000","chamfer_2d"],["Fillet2D","Radius=750","fillet_2d"]])(
  "%s without hover stages the real click and keeps the preselected first curve and document-unit inputs",async(name,raw,op)=>{
    const f=make({pre:["two"]});
    f.tool.start(name,raw,"mm",chart);
    const accepted=f.tool.pick(hit("one"));await tick();
    expect(f.execute).not.toHaveBeenCalled();
    const edit=op==="chamfer_2d"?{first_setback:1,second_setback:2}:{radius:0.75};
    expect(f.peek.mock.lastCall?.[1]).toMatchObject({edits:[{operation:op,incoming:"two",outgoing:"one",...edit}]});
    f.frame()!.rendered!();await accepted;
    expect(f.execute.mock.calls).toEqual(f.peek.mock.calls);
  });

it.each([
  ["Offset2D","Distance=60m",["one"]],
  ["Trim2D","From=0.25 To=0.75",["one"]],
  ["Fillet2D","Radius=1m",["one","two"]],
  ["Chamfer2D","First=1m Second=1m",["one","two"]],
] as const)("%s accepts its native result after a completed offscreen viewport opportunity",async(name,raw,pre)=>{
  const f=make({pre:[...pre]});
  f.tool.start(name,raw,"m",chart);
  const accepted=f.tool.finish();await tick();
  expect(f.execute).not.toHaveBeenCalled();
  await f.tool.finish(); // Repeated Enter neither publishes nor starts another stage.
  expect(f.peek).toHaveBeenCalledOnce();
  f.frame()!.frameUnavailable!();
  await accepted;
  expect(f.execute.mock.calls).toEqual(f.peek.mock.calls);
  expect(f.report.mock.calls.some(([,message])=>message.includes("bring the preview into view"))).toBe(false);
});

it("cancels an offscreen confirmation with Esc; its stale paint cannot write",async()=>{
  const f=make();
  f.tool.start("Trim2D","From=0 To=0.5","m",chart);
  const accepted=f.tool.pick(hit("one"));await tick();
  const frame=f.frame()!;
  f.tool.cancel();frame.frameUnavailable!();frame.rendered!();await accepted;
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.tool.active()).toBe(false);
});

it("an unavailable native preview cannot be committed; a subsequent viable pick uses one confirmation",async()=>{
  const f=make({autoDraw:true});
  f.peek.mockResolvedValueOnce(undefined);
  f.tool.start("Offset2D","Distance=1m","m",chart);
  await f.tool.pick(hit("one"));
  expect(f.execute).not.toHaveBeenCalled();
  await f.tool.pick(hit("two"));
  expect(f.execute.mock.calls).toEqual([f.peek.mock.calls[1]]);
  expect(f.execute.mock.lastCall?.[1]).toMatchObject({edits:[{curve:"two"}]});
});

it("a new native revision cannot publish a previously staged valid curve",async()=>{
  const f=make({pre:["one"]});
  f.tool.start("Offset2D","Distance=1m","m",chart);
  const accepted=f.tool.finish();await tick();
  f.advance();f.frame()!.rendered!();await accepted;
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.tool.active()).toBe(false);
});
