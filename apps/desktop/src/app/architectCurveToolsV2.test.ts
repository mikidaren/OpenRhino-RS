import {expect,it,vi} from "vitest";
import {createArchitectCurveToolsV2} from "./architectCurveToolsV2";
import type {M2Command,M2Ghost} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";

const v=(x:number,y:number,z:number)=>({x,y,z});
const chart={origin:v(3,4,5),x_axis:v(0,1,0),y_axis:v(0,0,1),normal:v(1,0,0)};
const curve=(id:string,owns=()=>true):EditHit=>({id,kind:"curve",owns});
const body:EditHit={id:"solid",kind:"body",owns:()=>true};
const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
const lease={documentId:"current",revision:7};
const ghost=(l=lease):M2Ghost=>({lease:l,curves:[],bodies:[],points:[]});
function create(pre:EditHit[]=[]){
  let mode:InteractiveSessionState|null=null,current=lease,seq=0;
  const peek=vi.fn(async(l:ExactAuthoringLeaseV2,_cmd:M2Command):Promise<M2Ghost|undefined>=>ghost(l));
  const execute=vi.fn(async(_l:ExactAuthoringLeaseV2,_cmd:M2Command)=>({kind:"published"}));
  const paint=vi.fn(),report=vi.fn();
  const ui=createArchitectCurveToolsV2({current:()=>current,selected:()=>pre,session:()=>mode,setSession:s=>{mode=s;},
    clear:()=>{},mint:()=>"new"+(++seq),peek,paint,execute,report});
  return {ui,peek,paint,execute,report,mode:()=>mode,advance:()=>{current={...current,revision:current.revision+1};}};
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
it("CloseCrv has a revocable native preview before Enter, and one-key valid preselection",async()=>{
  const f=create();f.ui.start("CloseCrv","","m",chart);f.ui.pick(curve("a"));f.ui.pick(curve("b"));
  await tick();expect(f.paint).toHaveBeenCalledWith(ghost());expect(f.execute).not.toHaveBeenCalled();
  f.ui.pickGroup!([curve("b")],"remove");await f.ui.finish();
  expect(f.execute.mock.calls[0][1]).toEqual({type:"replace_exact",edit:{operation:"close_curve",sources:["a"],output_prefix:"new1"}});
  const g=create([curve("pre")]);g.ui.start("CloseCrv","","m",chart);await tick();expect(g.execute).toHaveBeenCalledTimes(1);
});
it("Divide count, real units, multiple sources and MarkEnds are transported without constructing points in JS",async()=>{
  const f=create([curve("p"),curve("q")]);f.ui.start("Divide","","ft",chart);await tick();
  expect(f.peek.mock.calls[0][1]).toMatchObject({type:"divide_curve",division:{mode:"count",segments:4}});
  f.ui.text("Segments=8");f.ui.text("MarkEnds=No");f.ui.text("Length=30 cm");await tick();
  expect(f.execute).not.toHaveBeenCalled();await f.ui.finish();
  expect(f.execute.mock.calls[0][1]).toEqual({type:"divide_curve",output_prefix:"new1",sources:["p","q"],division:{mode:"length",spacing:.3},mark_ends:false});
});
it("accepts a bare number as confirmation only after Rust verifies the updated request",async()=>{
  const f=create([curve("a")]);f.ui.start("Divide","","m",chart);
  f.ui.text("Length");f.mode()!.exactCurveConstruction!.text("2");await tick();
  expect(f.execute.mock.calls[0][1]).toMatchObject({division:{mode:"length",spacing:2}});
});
it("bad dimensions, lengths or counts never commit a previous valid preview",async()=>{
  const f=create([curve("a")]);f.ui.start("Divide","","m",chart);await tick();
  for(const s of ["Segments=3.5","Length=0","MarkEnds=maybe","Segments=999999"]){
    f.ui.text(s);await f.ui.finish();expect(f.execute).not.toHaveBeenCalled();
  }
  f.ui.text("Segments=3");await tick();await f.ui.finish();expect(f.execute).toHaveBeenCalledTimes(1);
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
