import {describe,it,expect,vi} from "vitest";
import {createOrderedExactEditV2,type EditHit,type OffsetEdit} from "./orderedExactEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(3,4,5),x_axis:v(0,1,0),y_axis:v(0,0,1),normal:v(1,0,0)};
const hit=(id:string,kind:EditHit["kind"]="curve",owns=()=>true):EditHit=>({kind,id,owns});
function fixture(initial:EditHit[]=[]){
  let mode:InteractiveSessionState|null=null,rev=4,i=0;
  const execute=vi.fn(async(_l:ExactAuthoringLeaseV2,_cmd:Readonly<Record<string,unknown>>)=>({kind:"published"}));
  const peek=vi.fn(async(_l:ExactAuthoringLeaseV2,_c:OffsetEdit)=>undefined);
  const paint=vi.fn(),clear=vi.fn(),report=vi.fn(),setPicking=vi.fn();
  return {execute,peek,paint,clear,report,setPicking,mode:()=>mode,bump:()=>++rev,tool:createOrderedExactEditV2({
    setPicking,selected:()=>initial,current:()=>({documentId:"d",revision:rev}),
    session:()=>mode,setSession:next=>{mode=next;},clear,report,paint,mint:()=>`fresh${++i}`,peek,execute,
  })};
}
const tick=()=>new Promise(r=>setTimeout(r,0));
describe("Rhino ordered exact commands",()=>{
  it("collects Join operands without mutating before Enter, including shared surfaces",async()=>{
    for(const kind of ["curve","body"] as const){
      const f=fixture();f.tool.start("Join","","m",frame);
      f.tool.pick(hit("west",kind));await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();
      f.tool.pick(hit("east",kind));await f.tool.finish();await tick();
      expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},{type:"replace_exact",edit:{
        operation:"join",sources:["west","east"],result:"fresh1",chart:frame,closed:false}});
    }
  });
  it("retains exclusive operand picking across idle clicks, then releases on Escape or committed Join",async()=>{
    const f=fixture();
    f.tool.start("Join","","m",frame);f.tool.pick(hit("left"));await f.tool.finish();
    expect(f.setPicking.mock.calls).toEqual([[true]]);
    f.tool.cancel();expect(f.setPicking.mock.calls).toEqual([[true],[false]]);
    f.tool.start("Join","","m",frame);f.tool.pick(hit("left"));f.tool.pick(hit("right"));await f.tool.finish();await tick();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.setPicking.mock.calls).toEqual([[true],[false],[true],[false]]);
  });
  it("parses Offset Distance with optional spaces around =",()=>{
    const f=fixture([hit("line")]);
    expect(f.tool.start("Offset","Distance = 2","m",frame)).toBe(true);
    expect(f.report).not.toHaveBeenCalledWith("error","Offset: invalid distance.");
  });
  it("honors valid Join preselection but never applies after a selected proof expires",async()=>{
    let valid=true;const f=fixture([hit("a","curve",()=>valid),hit("b")]);
    f.tool.start("Join","","m",frame);valid=false;await tick();expect(f.execute).not.toHaveBeenCalled();
    valid=true;f.tool.start("Join","","m",frame);await tick();expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("freezes Split targets before cutters; point entities and free picked points are distinct",async()=>{
    const f=fixture();f.tool.start("Split","","m",frame);f.tool.pick(hit("wall","body"));f.tool.pick(hit("axis"));
    expect(f.execute).not.toHaveBeenCalled();await f.tool.finish();f.tool.pick(hit("blade"));f.tool.pick(hit("pt","point"));
    expect(f.tool.text("Point")).toBe(true);f.mode()?.exactCurveConstruction?.point([6,7,8]);await f.tool.finish();
    expect(f.execute.mock.calls[0][1]).toEqual({type:"replace_exact",edit:{operation:"split_batch",targets:["wall","axis"],cutters:["blade","pt"],
      points:[v(6,7,8)],chart:frame,output_prefix:"fresh1"}});expect(f.mode()).toBeNull();
  });
  it("does not substitute a selection ID for the physical Trim/Extend click; queues one atomic edit",async()=>{
    for(const name of ["Trim","Extend"] as const){
      const f=fixture();f.tool.start(name,"","m",frame);f.tool.pick(hit("blade"));await f.tool.finish();
      f.tool.pick(hit("absent"));f.tool.pick(hit("one"),v(3,6,8));f.tool.pick(hit("two"),v(3,1,2));
      expect(f.execute).not.toHaveBeenCalled();await f.tool.finish();await tick();
      expect(f.execute).toHaveBeenCalledTimes(1);
      expect(f.execute.mock.calls[0][1]).toEqual({type:"curve_edit",edits:(name==="Trim"?["one","two"]:["one"]).map((curve,i)=>({
        operation:name==="Trim"?"trim_picked":"extend_picked",curve,cutters:["blade"],pick:i?[-3,-3]:[2,3],chart:frame,
        ...(name==="Trim"?{output_prefix:"fresh1:"+i}:{})}))});
    }
  });
  it("groups multiple clicked Trim segments on an original source instead of editing stale descendants",async()=>{
    const f=fixture([hit("cut")]);f.tool.start("Trim","","m",frame);
    f.tool.pick(hit("a"),v(3,2,8));f.tool.pick(hit("a"),v(3,9,3));f.tool.pick(hit("a"),v(3,9,3));
    await f.tool.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edits:[{curve:"a",pick:[-2,3],additional_picks:[[5,-2]]}]});
  });
  it("replaces only the active stage and respects add/remove/toggle without silently filtering mixed groups",async()=>{
    const f=fixture();f.tool.start("Split","","m",frame);
    f.tool.pickGroup([hit("old")],"replace");f.tool.pickGroup([hit("final")],"replace");
    f.tool.pickGroup([hit("bad","point"),hit("other")],"replace"); // incompatible: previous selection survives
    f.tool.pickGroup([hit("added")],"add");f.tool.pickGroup([hit("added")],"remove");await f.tool.finish();
    f.tool.pickGroup([hit("x"),hit("y")],"replace");f.tool.pickGroup([hit("z")],"replace");
    f.tool.pickGroup([hit("p","point")],"add");f.tool.pickGroup([hit("z")],"toggle");
    await f.tool.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edit:{targets:["final"],cutters:["p"]}});
  });
  it("revokes all staged picks if the input plane or command generation changes",async()=>{
    let live=true;const f=fixture();f.tool.start("Trim","","m",frame,()=>live);
    f.tool.pick(hit("blade"));await f.tool.finish();f.tool.pick(hit("source"),v(3,4,5));live=false;
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
  });
  it("refuses an oversized marquee as a unit and limits cutters plus free points together to 64",async()=>{
    const f=fixture();f.tool.start("Split","","m",frame);
    f.tool.pick(hit("original"));f.tool.pickGroup(Array.from({length:65},(_,i)=>hit("target"+i)),"replace");
    await f.tool.finish();f.tool.pickGroup(Array.from({length:63},(_,i)=>hit("curve"+i)),"replace");
    f.tool.text("Point");const mode=f.mode()!.exactCurveConstruction!;
    mode.point([1,2,3]);mode.point([4,5,6]);expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("64"));
    await f.tool.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edit:{targets:["original"],points:[v(1,2,3)]}});
  });
  it("invalidates staged inputs on document change and Escape",async()=>{
    const f=fixture([hit("cutter")]);f.tool.start("Trim","","m",frame);f.tool.pick(hit("target"),v(3,6,7));f.bump();
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
    f.tool.start("Extend","","m",frame);f.tool.pick(hit("target"),v(3,6,7));f.tool.cancel();
    expect(await f.tool.finish()).toBe(false);expect(f.execute).not.toHaveBeenCalled();
  });
  it("sends separate immutable native hover and commit requests using the chosen offset side and units",async()=>{
    const f=fixture([hit("profile")]);f.tool.start("Offset","","mm",frame);
    f.mode()!.exactCurveConstruction!.point([3,6,5]);expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.text("250 mm");
    expect(f.mode()!.options.Distance).toBe("250 mm");
    f.mode()!.exactCurveConstruction!.hover!([3,6,5]);await tick();
    expect(f.peek.mock.calls[0][1].edits[0]).toMatchObject({operation:"offset_picked",curve:"profile",distance:.25,pick:[2,0]});
    expect(f.execute).not.toHaveBeenCalled();f.mode()!.exactCurveConstruction!.text("ThroughPoint");
    f.mode()!.exactCurveConstruction!.point([3,1,5]);await tick();
    expect(f.execute.mock.calls[0][1]).toMatchObject({type:"curve_edit",edits:[{distance:null,pick:[-3,0]}]});
  });
  it("supports two-click Extend without requiring Enter between boundary and target curve",async()=>{
    const f=fixture();f.tool.start("Extend","","m",frame);
    f.tool.pick(hit("boundary"));
    f.tool.pick(hit("target"),v(3,6,8));
    await tick();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.calls[0][1]).toEqual({
      type:"curve_edit",
      edits:[{operation:"extend_picked",curve:"target",cutters:["boundary"],pick:[2,3],chart:frame}],
    });
  });
  it("highlights the source curve and shows live Offset preview in both fixed-distance and ThroughPoint modes",()=>{
    let mode:InteractiveSessionState|null=null;
    const topFrame={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
    const curveCache={
      entityId:"profile",
      representation:"line" as const,
      placement:topFrame,
      positions:[[0,0,0],[10,0,0]] as readonly [[number,number,number],[number,number,number]],
    };
    const tool=createOrderedExactEditV2({
      selected:()=>[hit("profile")],
      current:()=>({documentId:"d",revision:4}),
      session:()=>mode,
      setSession:next=>{mode=next;},
      clear:vi.fn(),report:vi.fn(),paint:vi.fn(),mint:()=>"fresh1",
      peek:vi.fn(async()=>undefined),
      execute:vi.fn(async()=>({kind:"published"})),
      resolveCurve:id=>id==="profile"?curveCache:undefined,
    });
    tool.start("Offset","","m",topFrame);
    // Immediate mouse-driven preview in distance stage & source highlight
    const p0=mode!.exactCurveConstruction!.preview([5,3,0]);
    expect(p0?.curves).toHaveLength(1);
    expect(p0?.guideLines.length).toBeGreaterThanOrEqual(2);
    expect(p0?.dimensionLabel).toContain("3");
    // Fixed distance mode
    mode!.exactCurveConstruction!.text("2");
    const pFixed=mode!.exactCurveConstruction!.preview([5,5,0]);
    expect(pFixed?.curves).toHaveLength(1);
    expect(pFixed?.dimensionLabel).toContain("2");
    // Mouse-driven ThroughPoint mode
    mode!.exactCurveConstruction!.text("ThroughPoint");
    const pThrough=mode!.exactCurveConstruction!.preview([5,-4,0]);
    expect(pThrough?.curves).toHaveLength(1);
    expect(pThrough?.guideLines.length).toBeGreaterThanOrEqual(2);
    expect(pThrough?.dimensionLabel).toContain("4");
  });
});
