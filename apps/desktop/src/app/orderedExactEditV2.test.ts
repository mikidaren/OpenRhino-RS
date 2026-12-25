import {captureExactPreviewAuthorityV2,createExactInteractionRefV2} from "./exactPreviewAuthorityV2";
import {describe,it,expect,vi} from "vitest";
import {createOrderedExactEditV2,type EditHit,type OffsetEdit,type OffsetPairGhostV2,type OffsetPairPortV2} from "./orderedExactEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(3,4,5),x_axis:v(0,1,0),y_axis:v(0,0,1),normal:v(1,0,0)};
const hit=(id:string,kind:EditHit["kind"]="curve",owns=()=>true):EditHit=>({kind,id,owns});
function fixture(initial:EditHit[]=[],pairPreview?:OffsetPairPortV2){
  let mode:InteractiveSessionState|null=null,rev=4,i=0;
  const execute=vi.fn(async(_l:ExactAuthoringLeaseV2,_cmd:Readonly<Record<string,unknown>>)=>({kind:"published"}));
  const peek=vi.fn(async(_l:ExactAuthoringLeaseV2,_c:OffsetEdit)=>undefined);
  const paint=vi.fn(),clear=vi.fn(),report=vi.fn(),setPicking=vi.fn();
  return {execute,peek,paint,clear,report,setPicking,mode:()=>mode,bump:()=>++rev,tool:createOrderedExactEditV2({
    pairPreview,setPicking,selected:()=>initial,current:()=>({documentId:"d",revision:rev}),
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

describe("paired Offset with real-output acknowledgement",()=>{
  const loose:EditHit={...hit("rail"),offsetSource:()=>"loose"};
  function staged(c:OffsetEdit,generation=1){
    const base={documentId:"d",revision:4},owner=c.edits[0].output_prefix;
    const outputs=[1,2].map(i=>({id:owner+":"+i,kind:"curve" as const}));
    return {lease:{...base,owner,outputs,generation},projection:{...base,caches:[],unavailable:[],undoDepth:4,redoDepth:0,
      curveCaches:outputs.map(o=>({entityId:o.id,placement:frame,representation:"line" as const,positions:[[0,0,0],[1,0,0]] as const}))},
      side:vi.fn<NonNullable<OffsetPairGhostV2["side"]>>(async()=>"same"),mark:vi.fn(()=>true),cancel:vi.fn(async()=>({kind:"unchanged"})),commit:vi.fn(async()=>({kind:"published"}))};
  }
  const adapter=()=>({capture:vi.fn<OffsetPairPortV2["capture"]>(()=>()=>true),peek:vi.fn<OffsetPairPortV2["peek"]>(async(_l,c)=>staged(c)),show:vi.fn<OffsetPairPortV2["show"]>(),clear:vi.fn()});
  const pick=(f:ReturnType<typeof fixture>)=>f.mode()!.exactCurveConstruction!.point([3,5,8]);
  it("doesn't expose a missing renderer and does not silently commit single on an explicit Yes",async()=>{
    const f=fixture([loose]);f.tool.start("Offset","Distance = 2m","m",frame);
    expect(f.mode()?.options).not.toHaveProperty("BothSides");
    expect(f.tool.text("BothSides = Yes")).toBe(true);pick(f);await tick();
    expect(f.execute).not.toHaveBeenCalled();expect(f.peek).not.toHaveBeenCalled();expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("unavailable"));
  });
  it.each(["unknown","unsupported"] as const)("refuses %s rather than dropping the source metadata or falling back to single",async status=>{
    const port=adapter(),f=fixture([{...loose,offsetSource:()=>status}],port);
    f.tool.start("Offset","BothSides=Yes","m",frame);f.tool.text("Distance=2m");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);pick(f);await tick();
    expect(port.peek).not.toHaveBeenCalled();expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
  it("never renders a geometry-only lease for a bound source",async()=>{
    const port=adapter(),f=fixture([{...loose,offsetSource:()=>"bound"}],port);
    f.tool.start("Offset","BothSides=Yes","m",frame);f.tool.text("Distance=2m");pick(f);await tick();
    expect(port.peek).toHaveBeenCalledOnce();expect(port.show).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("binding"));
  });
  it("a changed or early click only requests a preview; a fresh click confirms the same fully drawn lease",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,7]);await tick();
    expect(f.mode()!.exactCurveConstruction!.preview([3,5,7])).toBeNull(); // pair uses only its two native outputs
    const [old,oldPaint]=port.show.mock.calls[0],ids=["fresh1:1","fresh1:2"];
    vi.mocked(old.side!).mockResolvedValueOnce("opposite");oldPaint(ids,old.projection);pick(f);await tick();const [actual,paint]=port.show.mock.calls[1];
    expect(old.cancel).toHaveBeenCalledOnce();expect(old.commit).not.toHaveBeenCalled();
    oldPaint(ids,old.projection);paint(ids,{...actual.projection});paint(ids.slice(0,1),actual.projection);paint([ids[0],ids[0]],actual.projection);
    pick(f);await tick();expect(actual.mark).not.toHaveBeenCalled();expect(actual.commit).not.toHaveBeenCalled();
    paint([...ids].reverse(),actual.projection);await tick();expect(actual.commit).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);pick(f);pick(f);await tick();
    expect(port.peek).toHaveBeenCalledTimes(2);expect(actual.mark).toHaveBeenCalledOnce();expect(actual.commit).toHaveBeenCalledOnce();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("uses a real side verdict for different pointer UV, without re-preparing the already drawn lease",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await tick();const [g,ack]=port.show.mock.calls[0];
    ack(["fresh1:1","fresh1:2"],g.projection);
    f.mode()!.exactCurveConstruction!.point([3,5.0000000000002,8.0000000000002]);await tick();
    expect(g.side).toHaveBeenCalledOnce();expect(g.commit).toHaveBeenCalledOnce();expect(port.peek).toHaveBeenCalledOnce();
  });
  it.each(["zero","unknown"] as const)("does not write or keep a confirmed grant for a %s native side",async answer=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,ack]=port.show.mock.calls[0];ack(["fresh1:1","fresh1:2"],g.projection);
    vi.mocked(g.side!).mockResolvedValue(answer);pick(f);await tick();
    expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
  });
  it("rejects a late same-side verdict after Escape",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,ack]=port.show.mock.calls[0];ack(["fresh1:1","fresh1:2"],g.projection);
    let release!:()=>void;vi.mocked(g.side!).mockImplementation(()=>new Promise(r=>{release=()=>r("same");}));
    pick(f);await tick();f.tool.cancel();release();await tick();expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();
  });
  it.each(["selection","plane"] as const)("rejects queued input after %s changes and restores the same value",async which=>{
    const port=adapter(),selection=createExactInteractionRefV2("A"),plane=createExactInteractionRefV2("Top");
    const changed=which==="selection"?selection:plane;
    port.capture.mockImplementation(()=>captureExactPreviewAuthorityV2(()=>({selectionVersion:selection.version,planeVersion:plane.version})));
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);const initial=changed.current;changed.current="Other";changed.current=initial;await tick();
    expect(port.peek).not.toHaveBeenCalled();expect(port.show).not.toHaveBeenCalled();
    pick(f);await tick();expect(f.tool.active()).toBe(false);expect(f.execute).not.toHaveBeenCalled();
  });
  it("does not commit when the prior rendered input is no longer current, including Escape",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,drawn]=port.show.mock.calls[0];
    drawn(["fresh1:1","fresh1:2"],g.projection);pick(f);f.tool.cancel();await tick();
    expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
  });
  it("requires the same captured authority when a confirmed commit leaves the ordered queue",async()=>{
    const port=adapter(),v=createExactInteractionRefV2("Top");
    port.capture.mockImplementation(()=>captureExactPreviewAuthorityV2(()=>({selectionVersion:0,planeVersion:v.version})));
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,drawn]=port.show.mock.calls[0];drawn(["fresh1:1","fresh1:2"],g.projection);
    pick(f);v.current="Front";v.current="Top";await tick();expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();
  });
  it("sends no preview or edit if the host cannot capture this input",async()=>{
    const port=adapter();port.capture.mockReturnValue(()=>false);const f=fixture([loose],port);
    f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");pick(f);await tick();
    expect(port.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
  });
  it("rejects ThroughPoint+Yes; explicit No restores the existing native single ThroughPoint command",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","BothSides = Yes","m",frame);f.tool.text("ThroughPoint");
    pick(f);await tick();expect(port.peek).not.toHaveBeenCalled();expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("not supported"));
    f.tool.text("BothSides=No");pick(f);await tick();
    const ed=(f.execute.mock.calls[0][1] as OffsetEdit).edits[0];expect(ed.distance).toBe(null);expect(ed).not.toHaveProperty("both_sides");
  });
  it("cancels a late native read when Yes changes to No, and never paints the retired pair",async()=>{
    const port=adapter();let resume!:()=>void,superseded!:OffsetPairGhostV2;
    port.peek.mockImplementationOnce(async(_l,c)=>{superseded=staged(c);await new Promise<void>(r=>{resume=r;});return superseded;});
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,7]);await tick();f.tool.text("BothSides=No");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);resume();await tick();
    expect(superseded.cancel).toHaveBeenCalledTimes(1);expect(port.show).not.toHaveBeenCalled();expect(f.peek).toHaveBeenCalledTimes(1);expect(f.execute).not.toHaveBeenCalled();
  });
  it("cancels an already presented lease when the live pick or workplane changes before paint",async()=>{
    let live=true;const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame,()=>live);
    f.tool.text("BothSides=Yes");pick(f);await tick();const [g,ack]=port.show.mock.calls[0];live=false;ack(["fresh1:1","fresh1:2"],g.projection);await tick();
    expect(g.cancel).toHaveBeenCalledTimes(1);expect(g.commit).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
  });
  it("cancels partial native results; clicking cannot execute a single offset",async()=>{
    const port=adapter();let partial!:OffsetPairGhostV2;
    port.peek.mockImplementation(async(_l,c)=>{const g=staged(c);return partial={...g,projection:{...g.projection,curveCaches:g.projection.curveCaches.slice(0,1)}};});
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");pick(f);await tick();
    expect(partial.cancel).toHaveBeenCalledTimes(1);expect(port.show).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
});
