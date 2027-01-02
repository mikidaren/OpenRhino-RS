import {expect,it,vi} from "vitest";
import {createArchitectCurveToolsV2} from "./architectCurveToolsV2";
import {createM2WorkbenchV2} from "./m2WorkbenchV2";
import { m2PreviewIds, m2PreviewPlan, m2PreviewRows } from "./m2PreviewV2";
import { isM2EditV2 } from "./m2NamesV2";
import {resolveCommandInput} from "../rhino/commands";
import type {M2Command,M2Ghost,M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {PreviewFrameV2} from "./splitResultPreviewV2";

const v=(x:number,y:number,z:number)=>({x,y,z});
const chart={origin:v(3,4,5),x_axis:v(0,1,0),y_axis:v(0,0,1),normal:v(1,0,0)};
const curve=(id:string,owns=()=>true):EditHit=>({id,kind:"curve",owns});
const body:EditHit={id:"solid",kind:"body",owns:()=>true};
const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
const lease={documentId:"current",revision:7};
const ghost=(l=lease):M2Ghost=>({lease:l,curves:[],bodies:[],points:[]});
function create(pre:EditHit[]=[],holdFrame=false){
  let mode:InteractiveSessionState|null=null,current=lease,seq=0;
  const peek=vi.fn(async(l:ExactAuthoringLeaseV2,_cmd:M2Command):Promise<M2Ghost|undefined>=>ghost(l));
  const execute=vi.fn(async(_l:ExactAuthoringLeaseV2,_cmd:M2Command)=>({kind:"published"}));
  const paint=vi.fn((g:(M2Ghost&PreviewFrameV2)|undefined)=>{if(!holdFrame)g?.rendered?.();}),report=vi.fn();
  const ports:M2ToolPorts={current:()=>current,selected:()=>pre,session:()=>mode,setSession:s=>{mode=s;},
    clear:()=>{},mint:()=>"new"+(++seq),peek,paint,execute,report};
  return {ui:createArchitectCurveToolsV2(ports),ports,peek,paint,execute,report,mode:()=>mode,
    advance:()=>{current={...current,revision:current.revision+1};}};
}
it("FilletCorners collects only exact curves and publishes the same previewed multisource replacement",async()=>{
  const f=create();expect(f.ui.start("FilletCorners","","mm",chart)).toBe(true);
  f.ui.pick(curve("a"));f.ui.pickGroup!([curve("b")],"add");await f.ui.finish();await tick();
  expect(f.execute).not.toHaveBeenCalled();expect(f.peek.mock.calls[f.peek.mock.calls.length-1]?.[1]).toMatchObject({edit:{radius:.001,sources:["a","b"]}});
  f.mode()!.exactCurveConstruction!.text("Radius=250 mm");await tick();
  expect(f.execute).not.toHaveBeenCalled();await f.ui.finish();
  const cmd={type:"replace_exact",edit:{operation:"fillet_corners",sources:["a","b"],output_prefix:"new1",chart,radius:.25}};
  expect(f.execute).toHaveBeenCalledWith(lease,cmd);expect(f.peek.mock.calls[f.peek.mock.calls.length-1]?.[1]).toBe(f.execute.mock.calls[0][1]);
  expect(f.mode()).toBeNull();
});
it("CloseCrv previews before Enter with either preselection or postselection",async()=>{
  const f=create();f.ui.start("CloseCrv","","m",chart);f.ui.pick(curve("a"));f.ui.pick(curve("b"));
  await tick();expect(f.paint).toHaveBeenCalledWith(ghost());expect(f.execute).not.toHaveBeenCalled();
  f.ui.pickGroup!([curve("b")],"remove");await f.ui.finish();
  expect(f.execute.mock.calls[0][1]).toEqual({type:"replace_exact",edit:{operation:"close_curve",sources:["a"],output_prefix:"new1"}});
  const g=create([curve("pre")]);g.ui.start("CloseCrv","","m",chart);await tick();
  expect(g.paint).toHaveBeenLastCalledWith(ghost());expect(g.execute).not.toHaveBeenCalled();
  expect(g.mode()?.prompt).toContain("Enter to close");
  await g.ui.finish();expect(g.execute).toHaveBeenCalledTimes(1);
  expect(g.execute.mock.calls[0][1]).toBe(g.peek.mock.calls[0][1]);
});
it("Divide count, real units, multiple sources and MarkEnds are transported without constructing points in JS",async()=>{
  const f=create([curve("p"),curve("q")]);f.ui.start("Divide","","ft",chart);await tick();
  expect(f.peek.mock.calls[0][1]).toMatchObject({type:"divide_curve",division:{mode:"count",segments:4}});
  f.ui.text("Segments=8");f.ui.text("MarkEnds=No");f.ui.text("Length=30 cm");await tick();
  expect(f.execute).not.toHaveBeenCalled();await f.ui.finish();
  expect(f.execute.mock.calls[0][1]).toEqual({type:"divide_curve",output_prefix:"new1",sources:["p","q"],division:{mode:"length",spacing:.3},mark_ends:false});
});
it("shows count and spacing point previews, then publishes exactly the last previewed native request",async()=>{
  const f=create([curve("a")]);
  const at=(...xs:number[]):M2Ghost=>({...ghost(),points:xs.map((x,i)=>({entityId:"new1:"+(i+1),point:v(x,0,0)}))});
  const count=at(0,2,4,6,8), spacing=at(3,6);
  f.peek.mockResolvedValueOnce(count);
  f.ui.start("Divide","","m",chart);
  await tick();
  expect(f.paint).toHaveBeenLastCalledWith(expect.objectContaining(count));
  f.peek.mockResolvedValueOnce(at(0,8/3,16/3,8));
  f.mode()!.exactCurveConstruction!.text("3");
  await tick();
  expect(f.peek).toHaveBeenLastCalledWith(lease,expect.objectContaining({division:{mode:"count",segments:3}}));
  expect(f.execute).not.toHaveBeenCalled();
  f.ui.text("Length");f.ui.text("MarkEnds=No");
  f.peek.mockResolvedValueOnce(spacing);
  f.mode()!.exactCurveConstruction!.text("3");
  await tick();
  const cmd=f.peek.mock.calls[f.peek.mock.calls.length-1]![1];
  expect(cmd).toEqual({type:"divide_curve",sources:["a"],output_prefix:"new1",division:{mode:"length",spacing:3},mark_ends:false});
  expect(f.paint).toHaveBeenLastCalledWith(expect.objectContaining(spacing));
  expect(f.execute).not.toHaveBeenCalled();
  const plan=m2PreviewPlan(cmd)!;
  const upserted=spacing.points.map(p=>p.entityId);
  expect(m2PreviewIds(plan,{upserted,removed:[]})).toEqual(upserted);
  expect(m2PreviewIds(plan,{upserted,removed:["a"]})).toBeUndefined();
  expect(m2PreviewIds(plan,{upserted:["new1:1","new1:3"],removed:[]})).toBeUndefined();
  expect(m2PreviewRows(plan,upserted,upserted.map(entityId=>({entityId,display:{kind:"point",status:"ready"}})))).toBe(true);
  f.mode()!.exactCurveConstruction!.finish?.();
  await tick();
  expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
  expect(f.execute.mock.calls[0]![1]).toBe(cmd);
  expect(f.mode()).toBeNull();
});

it("keeps the same Divide draft and point preview when rejecting an invalid entry",async()=>{
  const f=create([curve("a")]);
  f.ui.start("Divide","","m",chart);await tick();
  const shown=f.mode(), command=f.peek.mock.calls[0]![1];
  f.paint.mockClear();
  for(const s of ["Segments=3.5","Length=0","MarkEnds=maybe","Segments=999999"]){
    f.ui.text(s);
    expect(f.mode()).toBe(shown);
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("Previous preview kept."));
  }
  expect(f.peek).toHaveBeenCalledTimes(1);
  expect(f.paint).not.toHaveBeenCalled();
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,command]]);
});

it("keeps an inline SegmentLength through postselection without committing on selection Enter",async()=>{
  const f=create();
  expect(f.ui.start("Divide","_SegmentLength=25 cm","ft",chart)).toBe(true);
  expect(f.ui.active()).toBe(true);
  f.ui.pick(curve("p"));f.ui.pick(curve("q"));
  expect(f.peek).not.toHaveBeenCalled();
  await f.ui.finish();await tick();
  expect(f.mode()?.prompt).toContain("Length per segment");
  const cmd={type:"divide_curve",sources:["p","q"],output_prefix:"new1",division:{mode:"length",spacing:.25},mark_ends:true};
  expect(f.peek.mock.calls).toEqual([[lease,cmd]]);
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
});
it("refuses mixed and oversized selection as a unit without silently selecting a subset",async()=>{
  const f=create();f.ui.start("CloseCrv","","m",chart);
  f.ui.pickGroup!([curve("a"),body],"replace");await f.ui.finish();expect(f.peek).not.toHaveBeenCalled();
  f.ui.pickGroup!(Array.from({length:65},(_,i)=>curve("n"+i)),"replace");await f.ui.finish();expect(f.peek).not.toHaveBeenCalled();
  f.ui.pick(curve("ok"));await f.ui.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edit:{sources:["ok"]}});
});
it("never sends a stale output when a pending preview is revoked or Escape retires it",async()=>{
  let release!:(v:M2Ghost)=>void;let valid=true;
  const f=create([curve("a",()=>valid)]);f.peek.mockImplementation(()=>new Promise(r=>{release=r;}));
  f.ui.start("FilletCorners","","m",chart);await tick();
  const caught=f.ui.finish();valid=false;release(ghost());await caught;expect(f.execute).not.toHaveBeenCalled();expect(f.ui.active()).toBe(false);
  const g=create([curve("a")]);g.peek.mockImplementation(()=>new Promise(r=>{release=r;}));
  g.ui.start("Divide","","m",chart);await tick();g.ui.cancel();release(ghost());await tick();expect(g.paint).not.toHaveBeenCalledWith(ghost());expect(g.execute).not.toHaveBeenCalled();
});
it("rejects unavailable or foreign preview projections; an unrelated model edit cancels pending stages",async()=>{
  for(const result of [undefined,ghost({documentId:"old",revision:7})]){
    const f=create([curve("a")]);f.peek.mockResolvedValue(result);f.ui.start("FilletCorners","","m",chart);
    await f.ui.finish();expect(f.execute).not.toHaveBeenCalled();
    f.advance();await f.ui.finish();expect(f.ui.active()).toBe(false);
  }
});

it("advertises PointCount and Degree only for the exact Rebuild",()=>{
  expect(resolveCommandInput("Rebuild")?.options).toEqual({Count:"16"});
  expect(resolveCommandInput("_Rebuild 8 2",undefined,{authority:"exactV2"})?.options).toEqual({PointCount:"8",Degree:"2"});
});

it("Rebuild routes to one native in-place edit with caller Count and Degree",async()=>{
  expect(isM2EditV2("Rebuild","Count=12 Degree=4")).toBe(true);
  const f=create();
  f.ui.start("Rebuild","Count=12 Degree=4","m",chart);
  f.ui.pick(curve("original"));
  await f.ui.finish();await tick();
  expect(f.mode()?.options).toEqual({PointCount:"12",Degree:"4"});
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.ui.text("Count=bad")).toBe(true);
  expect(f.mode()?.options).toEqual({PointCount:"12",Degree:"4"});
  f.ui.text("Degree=5");await tick();
  const edit={type:"curve_edit",edits:[{operation:"rebuild_curves",sources:["original"],count:12,degree:5}]};
  expect(f.peek).toHaveBeenLastCalledWith(lease,edit);
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,edit]]);
});

it.each([true,false])("Rebuild previews all 65 legal curves in one preselection=%s transaction",async preselect=>{
  const hits=Array.from({length:65},(_,i)=>curve("curve:"+i));
  const f=create(preselect?hits:[]);
  f.ui.start("Rebuild","Count=4 Degree=3","m",chart);
  if(!preselect){
    expect(f.ui.pickGroup!(hits,"add")).toBe(true);
    expect(f.peek).not.toHaveBeenCalled();
    expect(f.execute).not.toHaveBeenCalled();
    await f.ui.finish();
  }
  await tick();
  const cmd={type:"curve_edit",edits:[{
    operation:"rebuild_curves",sources:hits.map(h=>h.id),count:4,degree:3,
  }]};
  expect(f.peek.mock.calls).toEqual([[lease,cmd]]);
  expect(m2PreviewPlan(cmd)).toBeDefined();
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
  expect(f.execute.mock.calls[0][1]).toBe(f.peek.mock.calls[0][1]);
});

it("retains the native Rebuild source limit without changing the other architect tool limits",async()=>{
  const hits=Array.from({length:257},(_,i)=>curve("curve:"+i));
  const native=create(hits.slice(0,256));
  native.ui.start("Rebuild","Count=4 Degree=3","m",chart);await tick();
  expect(native.peek.mock.calls[0][1]).toMatchObject({edits:[{sources:hits.slice(0,256).map(h=>h.id)}]});
  const rejected=create(hits);
  rejected.ui.start("Rebuild","Count=4 Degree=3","m",chart);await tick();
  expect(rejected.peek).not.toHaveBeenCalled();
  expect(rejected.execute).not.toHaveBeenCalled();
  const divide=create(hits.slice(0,65));
  divide.ui.start("Divide","","m",chart);await tick();
  expect(divide.peek).not.toHaveBeenCalled();
});

it.each([
  ["_Curve PointCount=12 Degree=11",12,11],
  ["Curve 12 11",12,11],
  ["_Curve",10,3],
] as const)("Rebuild treats %s as a routing hint, not an option error",async(raw,count,degree)=>{
  const f=create([curve("named-rail")]);
  const ui=createM2WorkbenchV2(f.ports,()=>undefined,()=>{});
  ui.start("Rebuild",raw,"m",chart);await tick();
  expect(f.mode()?.options).toEqual({PointCount:String(count),Degree:String(degree)});
  expect(f.report.mock.calls.some(([level])=>level==="error")).toBe(false);
  const cmd={type:"curve_edit",edits:[{operation:"rebuild_curves",sources:["named-rail"],count,degree}]};
  expect(f.peek.mock.calls).toEqual([[lease,cmd]]);
  expect(f.execute).not.toHaveBeenCalled();
  await ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
});

it("admits only native ready curve displays of the same stable source IDs for Rebuild",()=>{
  const plan=m2PreviewPlan({type:"curve_edit",edits:[{operation:"rebuild_curves",sources:["line-a","line-b"],count:4,degree:3}]});
  expect(plan).toBeDefined();
  expect(m2PreviewIds(plan!,{upserted:["line-b"],removed:[]})).toEqual(["line-b"]);
  expect(m2PreviewIds(plan!,{upserted:["copy"],removed:[]})).toBeUndefined();
  expect(m2PreviewIds(plan!,{upserted:["line-b"],removed:["line-b"]})).toBeUndefined();
  expect(m2PreviewRows(plan!,["line-b"],[{entityId:"line-b",display:{kind:"curve",status:"ready"}}])).toBe(true);
  expect(m2PreviewRows(plan!,["line-b"],[{entityId:"line-b",display:{kind:"curve",status:"unavailable"}}])).toBe(false);
});


it.each([
  ["Degree","2",10,2],
  ["Degree","8",10,8],
  ["Degree","9",10,9],
  ["Degree","10",11,10],
  ["Degree","11",12,11],
  ["PointCount","12",12,3],
  ["Count","8",8,3],
  ["","6",6,3],
] as const)("Rebuild %s previews a bare value without submitting",async(option,value,count,degree)=>{
  const f=create([curve("original")]);
  f.ui.start("Rebuild","","m",chart);await tick();
  f.paint.mockClear();
  if(option){
    f.mode()!.exactCurveConstruction!.text(option);
    expect(f.mode()!.prompt).toContain(option==="Degree"?"degree":"control point count");
  }
  expect(f.peek).toHaveBeenCalledTimes(1);
  expect(f.paint).not.toHaveBeenCalled();
  f.mode()!.exactCurveConstruction!.text(value);await tick();
  const cmd={type:"curve_edit",edits:[{operation:"rebuild_curves",sources:["original"],count,degree}]};
  expect(f.peek).toHaveBeenLastCalledWith(lease,cmd);
  expect(f.paint.mock.calls).toEqual([[ghost()]]);
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
  expect(f.execute.mock.calls[0][1]).toBe(f.peek.mock.calls[1][1]);
});

it("Rebuild adjusts the companion option when changing one value, without altering an invalid explicit pair",async()=>{
  const f=create([curve("original")]);
  f.ui.start("Rebuild","_PointCount=4 _Degree=3","m",chart);await tick();
  expect(f.peek).toHaveBeenCalledTimes(1);
  f.ui.text("Degree=6");await tick();
  expect(f.mode()?.options).toEqual({PointCount:"7",Degree:"6"});
  f.ui.text("PointCount=3");await tick();
  expect(f.mode()?.options).toEqual({PointCount:"3",Degree:"2"});
  const current=f.mode();f.paint.mockClear();
  f.ui.text("Count=2 Degree=3");await tick();
  expect(f.mode()).toBe(current);
  expect(f.paint).not.toHaveBeenCalled();
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls[0][1]).toBe(f.peek.mock.calls[2][1]);
  const g=create([curve("original")]);g.ui.start("Rebuild","8 2","m",chart);await tick();
  expect(g.peek.mock.calls[0][1]).toMatchObject({edits:[{count:8,degree:2}]});
  expect(g.execute).not.toHaveBeenCalled();
});

it("Rebuild keeps the old draw until the new candidate, and a fast Enter waits for its actual frame",async()=>{
  const f=create([curve("original")],true);
  const ui=createM2WorkbenchV2(f.ports,()=>undefined,()=>{});
  const draft=(n:number):M2Ghost=>({...ghost(),curves:[{representation:"line",entityId:"original",placement:chart,positions:[[0,0,0],[n,0,0]]}]});
  f.peek.mockResolvedValueOnce(draft(10));
  ui.start("Rebuild","","m",chart);await tick();
  const old=f.paint.mock.lastCall![0]!;
  expect(old).toMatchObject(draft(10));
  old.rendered!();
  let release!:(g:M2Ghost)=>void;
  f.peek.mockImplementationOnce(()=>new Promise(r=>{release=r;}));
  ui.text("PointCount=12");await tick();
  f.peek.mockResolvedValueOnce(draft(14));ui.text("PointCount=14");
  const accept=ui.finish();await tick();
  expect(f.paint.mock.lastCall![0]).toBe(old);
  expect(f.execute).not.toHaveBeenCalled();
  release(draft(12));await tick();
  const final=f.paint.mock.lastCall![0]!;
  expect(final).toMatchObject(draft(14));
  expect(f.paint).toHaveBeenCalledTimes(2);
  old.rendered!();
  await ui.finish(); // A repeated Enter must not send another write.
  expect(f.execute).not.toHaveBeenCalled();
  final.rendered!();await accept;
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute.mock.calls[0][1]).toBe(f.peek.mock.calls[2][1]);
});

it.each(["Rebuild","CloseCrv","Divide","FilletCorners"])("%s accepts an already drawn preview without another frame",async name=>{
  const f=create([curve("original")],true);
  f.peek.mockResolvedValueOnce({...ghost(),points:[{entityId:"drawn",point:v(0,0,0)}]});
  f.ui.start(name,"","m",chart);await tick();
  f.paint.mock.lastCall![0]!.rendered!();
  await f.ui.finish();
  expect(f.peek).toHaveBeenCalledTimes(1);
  expect(f.paint.mock.calls).toHaveLength(2); // One draw, then cleanup, no repaint.
  expect(f.execute.mock.calls).toEqual([[lease,f.peek.mock.calls[0][1]]]);
});

it("rechecks the viewport at Divide confirmation and Escape cancels a pending frame",async()=>{
  const points={...ghost(),points:[{entityId:"drawn",point:v(0,0,0)}]};
  const f=create([curve("a")],true);
  f.peek.mockResolvedValue(points);f.ui.start("Divide","","m",chart);await tick();
  const old=f.paint.mock.lastCall![0]!;
  old.frameUnavailable!();
  const confirm=f.ui.finish();await tick();
  const retried=f.paint.mock.lastCall![0]!;
  expect(retried).not.toBe(old);
  expect(f.peek).toHaveBeenCalledTimes(1);
  expect(f.execute).not.toHaveBeenCalled();
  retried.frameUnavailable!();await confirm;
  expect(f.execute).toHaveBeenCalledTimes(1);
  const g=create([curve("a")],true);
  g.peek.mockResolvedValue(points);g.ui.start("Divide","","m",chart);await tick();
  const oldDraw=g.paint.mock.lastCall![0]!,cancelled=g.ui.finish();
  await tick();g.ui.cancel();oldDraw.rendered!();await cancelled;
  expect(g.execute).not.toHaveBeenCalled();
});

it.each(["CloseCrv","FilletCorners"] as const)("%s commits an offscreen native result on the original Enter",async name=>{
  const f=create([curve("profile")],true);
  f.peek.mockResolvedValue({...ghost(),curves:[{entityId:"new1:1",representation:"nurbs_polyline",
    placement:chart,positions:[[0,0,0],[1,1,0],[0,0,0]]}]});
  f.ui.start(name,"","m",chart);
  const accepted=f.ui.finish();await tick();
  expect(f.execute).not.toHaveBeenCalled();
  f.paint.mock.lastCall![0]!.frameUnavailable!();await accepted;
  expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute.mock.calls[0][1]).toBe(f.peek.mock.lastCall![1]);
});

it("FilletCorners Radius keeps the rendered candidate until a valid radius is entered",async()=>{
  const f=create([curve("profile")]);
  f.ui.start("FilletCorners","","m",chart);await tick();
  expect(f.paint).toHaveBeenLastCalledWith(ghost());
  f.paint.mockClear();
  f.mode()!.exactCurveConstruction!.text("Radius");
  expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("radius"));
  f.mode()!.exactCurveConstruction!.text("0");
  expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("Previous preview kept"));
  expect(f.peek).toHaveBeenCalledTimes(1);
  expect(f.paint).not.toHaveBeenCalled();
  expect(f.execute).not.toHaveBeenCalled();
  f.mode()!.exactCurveConstruction!.text("250 mm");await tick();
  const cmd={type:"replace_exact",edit:{operation:"fillet_corners",sources:["profile"],output_prefix:"new1",chart,radius:.25}};
  expect(f.peek).toHaveBeenLastCalledWith(lease,cmd);
  expect(f.execute).not.toHaveBeenCalled();
  await f.ui.finish();
  expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
  expect(f.execute.mock.calls[0][1]).toBe(f.peek.mock.calls[1][1]);
});


it("cancels the active Rebuild from the command bar without leaving a ghost or viewport picker",async()=>{
  const f=create([curve("original")]),picking=vi.fn();
  const tool=createM2WorkbenchV2(f.ports,()=>undefined,picking);
  tool.start("Rebuild","","m",chart);await tick();
  const earlier=f.mode()!;
  expect(f.paint).toHaveBeenLastCalledWith(ghost());
  expect(picking).toHaveBeenCalledWith(true);
  tool.text("PointCount=9");await tick();
  earlier.exactDocumentCancel!();
  expect(tool.active()).toBe(true);
  expect(f.paint).toHaveBeenLastCalledWith(ghost());
  f.mode()!.exactDocumentCancel!();await tick();
  expect(tool.active()).toBe(false);
  expect(picking).toHaveBeenLastCalledWith(false);
  expect(f.paint).toHaveBeenLastCalledWith(undefined);
  expect(f.mode()).toBeNull();
  expect(f.execute).not.toHaveBeenCalled();
});

it("retains positional Rebuild 8 2 for a postselected curve through the shared workbench",async()=>{
  const f=create([],true),picking=vi.fn();
  f.peek.mockResolvedValueOnce({...ghost(),curves:[{entityId:"rail",representation:"nurbs_polyline",
    placement:chart,positions:[[0,0,0],[1,1,0],[2,0,0]]}]});
  const tool=createM2WorkbenchV2(f.ports,()=>undefined,picking);
  expect(tool.start("Rebuild","8 2","mm",chart)).toBe(true);
  expect(tool.pick(curve("rail"))).toBe(true);
  await tool.finish();await tick();
  const edit={type:"curve_edit",edits:[{operation:"rebuild_curves",sources:["rail"],count:8,degree:2}]};
  expect(f.peek).toHaveBeenLastCalledWith(lease,edit);
  expect(f.execute).not.toHaveBeenCalled();
  const finished=tool.finish();await tick();
  const frame=f.paint.mock.lastCall![0]!;
  expect(f.execute).not.toHaveBeenCalled();
  frame.frameUnavailable!();await finished;
  expect(f.execute.mock.calls).toEqual([[lease,edit]]);
});

it("Rebuild Escape cancels one pending Enter before an offscreen opportunity",async()=>{
  const f=create([curve("profile")],true);
  f.peek.mockResolvedValue({...ghost(),curves:[{entityId:"profile",representation:"nurbs_polyline",
    placement:chart,positions:[[0,0,0],[1,1,1],[2,0,0]]}]});
  f.ui.start("Rebuild","PointCount=6 Degree=3","m",chart);await tick();
  const accepted=f.ui.finish();await tick();
  const frame=f.paint.mock.lastCall![0]!;
  f.ui.cancel();
  frame.frameUnavailable!();await accepted;
  expect(f.execute).not.toHaveBeenCalled();
});

it.each(["successive clicks","add and remove"] as const)(
  "bare postselected Rebuild retains every chosen curve after %s and waits for the second Enter",async gesture=>{
    const f=create([],true),tool=createM2WorkbenchV2(f.ports,()=>undefined,vi.fn());
    const a=curve("rail-a"),b=curve("rail-b"),c=curve("rail-c");
    const sources=gesture==="successive clicks"?[a.id,b.id]:[a.id,c.id];
    const preview:M2Ghost={...ghost(),curves:sources.map(entityId=>({entityId,
      representation:"nurbs_polyline",placement:chart,positions:[[0,0,0],[1,1,0],[2,0,0]]}))};
    f.peek.mockResolvedValue(preview);
    expect(tool.start("Rebuild","","m",chart)).toBe(true);
    expect(f.mode()?.exactTransformPostSelect?.()).toBe(true);
    expect(tool.pickGroup!([a],"add")).toBe(true);
    if(gesture==="successive clicks")expect(tool.pick(b)).toBe(true);
    else{
      expect(tool.pickGroup!([b,c],"add")).toBe(true);
      expect(tool.pickGroup!([b],"remove")).toBe(true);
    }
    await tick();
    expect(f.peek).not.toHaveBeenCalled();
    expect(f.execute).not.toHaveBeenCalled();
    await tool.finish();
    await tick();
    expect(f.mode()?.selectedTargetIds).toEqual(sources);
    expect(f.peek).toHaveBeenLastCalledWith(lease,{type:"curve_edit",edits:[
      {operation:"rebuild_curves",sources,count:10,degree:3},
    ]});
    expect(f.execute).not.toHaveBeenCalled();
    const submitted={type:"curve_edit",edits:[{operation:"rebuild_curves",sources,count:7,degree:3}]};
    expect(tool.text("PointCount=7 Degree=3")).toBe(true);
    const finish=tool.finish();
    await tick();
    expect(f.peek).toHaveBeenLastCalledWith(lease,submitted);
    expect(f.execute).not.toHaveBeenCalled();
    f.paint.mock.lastCall![0]!.rendered!();
    await finish;
    expect(f.execute.mock.calls).toEqual([[lease,submitted]]);
    expect(f.execute.mock.calls[0]![1]).toBe(f.peek.mock.lastCall![1]);
    expect(tool.active()).toBe(false);
  },
);
