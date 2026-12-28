import {describe,expect,it,vi} from "vitest";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {createExactCornerToolV2} from "./exactCornerToolV2";
import type {ExactCornerCommandV2} from "./exactCurveEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {formatMeasurement} from "../core/measurement";
import type {KernelLineRenderCacheV2,KernelCurveRenderCacheV2} from "./kernelReadProjectionV2";

type Pt=[number,number,number];
const xyz=(x:number,y:number,z=0)=>({x,y,z});
const frame={origin:xyz(0,0),x_axis:xyz(1,0),y_axis:xyz(0,1),normal:xyz(0,0,1)};
const lease={documentId:"exact",revision:8};
const line=(id:string,start:ReturnType<typeof xyz>,dx:number,dy:number,dz=0):KernelLineRenderCacheV2=>
  ({entityId:id,representation:"line",placement:{...frame,origin:start},positions:[[0,0,0],[dx,dy,dz]]});
const horizontal=line("left",xyz(-8,0),10,0), vertical=line("up",xyz(0,-2),0,10);
const hit=(cache:KernelCurveRenderCacheV2,x:number,y:number,z=0)=>({pick:{...lease,kind:"curve" as const,entityId:cache.entityId},point:xyz(x,y,z)});
const left=hit(horizontal,-4,0),up=hit(vertical,0,5);
const bridge=line("connector",xyz(-.5,0),.5,.5);
const draftCurves=(cmd:ExactCornerCommandV2,a:KernelCurveRenderCacheV2,b:KernelCurveRenderCacheV2,
  result:KernelCurveRenderCacheV2=bridge)=>cmd.edits[0].join||cmd.edits[0].connector_only?[result]:[a,b,result];
const ghost=(curves:readonly KernelCurveRenderCacheV2[],trimSources:readonly string[])=>expect.objectContaining({lease,curves,trimSources,bodies:[],points:[]});
type CornerPaint=Parameters<typeof createExactCornerToolV2>[0]["paint"];
const draw=(g:Parameters<CornerPaint>[0])=>g?.rendered?.();
const fixture=(a=horizontal,b=vertical,autoDraw=true)=>{
  const caches=new Map([[a.entityId,a],[b.entityId,b]]);
  type Ports=Parameters<typeof createExactCornerToolV2>[0];
  const execute=vi.fn<Ports["execute"]>(async()=>({kind:"published"})), peek=vi.fn<Ports["peek"]>(async(_,cmd)=>draftCurves(cmd,a,b)),
    paint=vi.fn<CornerPaint>(g=>{if(autoDraw)draw(g);}),report=vi.fn();
  const setPicking=vi.fn();
  const f=createExactCornerToolV2({current:()=>lease,resolve:p=>caches.get(p.entityId),mintId:()=>"connector",execute,peek,paint,report,setPicking});
  return {...f,execute,peek,paint,report,setPicking};
};

describe("exact picked corner",()=>{
  it("reserves ordered picking through both retained-side clicks, then releases after confirm or Escape",async()=>{
    const f=fixture();
    expect(f.start("Fillet","Radius=.2m","m",frame)).toBe(true);
    expect(f.setPicking).toHaveBeenLastCalledWith(true);
    await f.pick(left);await f.hover(up);
    expect(f.setPicking.mock.calls).toEqual([[true]]);
    await f.pick(up);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.setPicking.mock.calls).toEqual([[true],[false]]);
    expect(f.start("Chamfer","Distances=.2m,.3m","m",frame)).toBe(true);
    await f.pick(left);f.cancel();
    expect(f.setPicking.mock.calls).toEqual([[true],[false],[true],[false]]);
  });

  it.each([
    ["crossing",horizontal,vertical],
    ["shared endpoint",line("left",xyz(-8,0),8,0),line("up",xyz(0,0),0,8)],
    ["extended",line("left",xyz(-8,0),6,0),line("up",xyz(0,2),0,6)],
  ])("uses an atomic native edit for %s only on the second click", async (_,a,b)=>{
    const f=fixture(a,b);
    expect(f.start("Fillet","","m",frame)).toBe(true);
    expect(f.text("1.5")).toBe(true);
    expect(await f.pick(left)).toBe(true);
    expect(f.text("Radius=50cm")).toBe(true);
    expect(await f.finish()).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    await f.hover(up);
    const cmd={type:"curve_edit",edits:[{operation:"fillet_2d_directed",chart:frame,incoming:"left",outgoing:"up",
      connector:"connector",radius:.5,extend:true,engineering:true}]};
    expect(f.peek).toHaveBeenCalledWith(lease,cmd);
    expect(f.paint).toHaveBeenLastCalledWith(ghost([a,b,bridge],["left","up"]));
    expect(f.execute).not.toHaveBeenCalled();
    expect(await f.pick(up)).toBe(true);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(lease,cmd);
    expect(f.finish()).toBe(false);
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });

  it.each(["Fillet","Chamfer"] as const)("%s waits for the actual frame of a fast second pick without requiring another click",async name=>{
    const f=fixture(horizontal,vertical,false);
    f.start(name,name==="Fillet"?"Radius=500mm":"Distances=500mm,750mm","m",frame);
    await f.pick(left);
    const accepted=f.pick(up);
    await vi.waitFor(()=>expect(f.paint.mock.lastCall?.[0]?.rendered).toBeTypeOf("function"));
    expect(f.execute).not.toHaveBeenCalled();
    f.paint.mock.lastCall![0]!.rendered!();
    await accepted;
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.lastCall?.[1]).toEqual(f.peek.mock.lastCall?.[1]);
  });

  it("uses the latest typed radius, not a superseded draw, and accepts an actual offscreen opportunity",async()=>{
    const f=fixture(horizontal,vertical,false);
    f.start("Fillet","Radius=.5m","m",frame);await f.pick(left);await f.hover(up);
    const old=f.paint.mock.lastCall![0]!;
    f.text("Radius=.75m");
    const accepted=f.pick(up);
    await vi.waitFor(()=>expect(f.paint.mock.lastCall![0]).not.toBe(old));
    old.rendered!();
    expect(f.execute).not.toHaveBeenCalled();
    f.paint.mock.lastCall![0]!.frameUnavailable!();
    await accepted;
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.lastCall?.[1].edits[0]).toMatchObject({radius:.75});
  });

  it("Escape retires a fast corner awaiting its frame without writing",async()=>{
    const f=fixture(horizontal,vertical,false);
    f.start("Fillet","Radius=.5m","m",frame);await f.pick(left);
    const accepted=f.pick(up);
    await vi.waitFor(()=>expect(f.paint.mock.lastCall?.[0]?.rendered).toBeTypeOf("function"));
    const pending=f.paint.mock.lastCall![0]!;
    f.cancel();pending.rendered!();await accepted;
    expect(f.execute).not.toHaveBeenCalled();
  });

  it("preserves unequal Chamfer distances in click order",async()=>{
    const first=line("left",xyz(-8,0),10,0), second=line("up",xyz(0,-8),0,10);
    const f=fixture(first,second);
    f.start("Chamfer","Distances=30cm,1m","m",frame);
    await f.pick(hit(first,1,0));
    await f.pick(hit(second,0,-5));
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{operation:"chamfer_2d_directed",incoming:"left",outgoing:"up",
      retained_picks:[xyz(1,0),xyz(0,-5)],first_setback:.3,second_setback:1}]});
  });
  it.each([-1,1] as const)("previews and commits the same tilted oblique Chamfer for side %s",async side=>{
    const tilted={...frame,origin:xyz(10,20,30),y_axis:xyz(0,.8,.6),normal:xyz(0,-.6,.8)};
    const first=line("first",xyz(0,20,30),20,0),second=line("second",xyz(0,12,24),20,16,12);
    const a=hit(first,10+side*4,20,30),b=hit(second,10+side*4,20+side*3.2,30+side*2.4);
    const f=fixture(first,second);f.start("Chamfer","Distances=30cm,1m","m",tilted);
    await f.pick(a);await f.hover(b);
    const cmd={type:"curve_edit",edits:[{operation:"chamfer_2d_directed",chart:tilted,incoming:"first",
      outgoing:"second",connector:"connector",retained_picks:[a.point,b.point],first_setback:.3,second_setback:1,extend:true}]};
    expect(f.peek).toHaveBeenCalledWith(lease,cmd);
    expect(f.execute).not.toHaveBeenCalled();
    await f.pick(b);expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
  });
  it("preserves both far ends when both lines begin at the same corner",async()=>{
    const a=line("left",xyz(0,0),-4,0), b=line("up",xyz(0,0),0,5);
    const f=fixture(a,b);f.start("Fillet","Radius=.5","m",frame);
    await f.pick(hit(a,-2,0));await f.pick(hit(b,0,3));
    expect(f.execute.mock.calls[0]?.[1].edits[0]).toMatchObject({
      incoming:"up",outgoing:"left",reverse_incoming:true,radius:.5});
  });

  it("keeps Trim=No and Join=Yes distinct without losing pending picks",async()=>{
    const f=fixture();
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    f.text("Join=Yes");
    f.text("Trim=No");
    await f.hover(up);await f.pick(up);
    expect(f.peek).not.toHaveBeenCalled();
    expect(f.execute).not.toHaveBeenCalled();
    f.text("Join=No");await f.hover(up);
    const edit=f.peek.mock.lastCall![1];
    expect(edit.edits[0]).toMatchObject({operation:"fillet_2d_directed",connector_only:true,radius:.5});
    expect(f.paint).toHaveBeenLastCalledWith(ghost([bridge],[]));
    await f.pick(up);
    expect(f.execute.mock.calls).toEqual([[lease,edit]]);
    expect(f.report).toHaveBeenLastCalledWith("result",expect.stringContaining("Original curves unchanged"));
  });
  it.each(["Fillet","Chamfer"] as const)("uses the same native joined %s draft and commits on the next pick",async name=>{
    const f=fixture();
    f.start(name,name==="Fillet"?"Radius=.5":"Distances=1,2","m",frame);
    await f.pick(left);
    expect(f.text("Join=Yes")).toBe(true);
    await f.hover(up);
    const edit=f.peek.mock.lastCall![1];
    expect(edit.edits[0]).toMatchObject({join:true,incoming:"left",outgoing:"up",connector:"connector"});
    expect(edit.edits[0]).not.toHaveProperty("connector_only");
    expect(f.paint).toHaveBeenLastCalledWith(ghost([bridge],["left","up"]));
    expect(f.execute).not.toHaveBeenCalled();
    await f.pick(up);
    expect(f.execute.mock.calls).toEqual([[lease,edit]]);
    expect(f.active()).toBe(false);
  });
  it("Chamfer Trim=No previews and sends the same unequal setbacks without a third pick",async()=>{
    const f=fixture();
    f.start("Chamfer","Distances=1m,2m Trim=No","m",frame);
    await f.pick(left);await f.hover(up);
    const edit=f.peek.mock.lastCall![1];
    expect(edit.edits[0]).toMatchObject({operation:"chamfer_2d_directed",connector_only:true,
      first_setback:1,second_setback:2,retained_picks:[left.point,up.point],extend:true});
    expect(f.execute).not.toHaveBeenCalled();
    await f.pick(up);
    expect(f.execute.mock.calls).toEqual([[lease,edit]]);
  });
  it("masks only the rewritten sources in a native partial corner delta",async()=>{
    const f=fixture();
    const trimmedUp=line("up",xyz(0,2),0,6);
    f.peek.mockResolvedValueOnce([trimmedUp,bridge]);
    f.start("Chamfer","Distances=1m,2m","m",frame);
    await f.pick(left);await f.hover(up);
    expect(f.paint).toHaveBeenLastCalledWith(ghost([trimmedUp,bridge],["up"]));
    expect(f.execute).not.toHaveBeenCalled();
    await f.pick(up);
    expect(f.execute.mock.calls).toEqual([[lease,f.peek.mock.calls[0]![1]]]);
  });

  it("does not accept a new radius after the second click while a hover lease retires",async()=>{
    const f=fixture();
    let release=()=>{};
    f.peek.mockImplementationOnce(()=>new Promise(done=>{release=()=>done([horizontal,vertical,bridge]);}));
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    const hover=f.hover(up);
    const click=f.pick(up);
    expect(f.text("Radius=2")).toBe(true);
    expect(f.report).toHaveBeenLastCalledWith("info","Fillet: finishing the current corner.");
    expect(f.execute).not.toHaveBeenCalled();
    release();await hover;await click;
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{radius:.5}]});
  });

  it("never edits an opposite side, stale hit, or canceled preview",async()=>{
    const f=fixture();
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    await f.pick(hit(vertical,0,0));
    await f.pick({...up,pick:{...up.pick,revision:7}});
    expect(f.execute).not.toHaveBeenCalled();
    f.start("Fillet","Radius=.5","m",frame);await f.pick(left);
    const preview=f.hover(up);f.cancel(false);await preview;
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
  });
});

describe("Fillet Rhino interactive radius",()=>{
  type Ports=Parameters<typeof createExactCornerToolV2>[0];
  const interactiveFixture=(pre:readonly ReturnType<typeof hit>[]=[],a=horizontal,b=vertical)=>{
    const caches=new Map([[a.entityId,a],[b.entityId,b]]);
    let session:InteractiveSessionState|null=null;
    const execute=vi.fn<Ports["execute"]>(async()=>({kind:"published"}));
    const peek=vi.fn<Ports["peek"]>(async(_,cmd)=>draftCurves(cmd,a,b));
    const paint=vi.fn(draw),report=vi.fn();
    const setSession=vi.fn<(s:InteractiveSessionState|null)=>void>(s=>{session=s;});
    const f=createExactCornerToolV2({
      current:()=>lease,resolve:p=>caches.get(p.entityId),mintId:()=>"connector",
      execute,peek,paint,report,
      selected:()=>pre.map(h=>h.pick),session:()=>session,setSession,
    });
    return {...f,execute,peek,paint,report,setSession,session:()=>session};
  };

  it("enters interactive radius immediately for 2 pre-selected lines with closer ends",async()=>{
    // Click far out on the retained sides; the closer ends (-8,0) and (0,-2) must form the corner.
    const f=interactiveFixture([hit(horizontal,-4,0),hit(vertical,0,5)]);
    expect(f.start("Fillet","","m",frame)).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    const mode=f.session();
    expect(mode).toMatchObject({commandName:"Fillet",stepIndex:2,canFinishWithEnter:true,
      prompt:"Fillet: drag mouse to adjust radius, click or press Enter to apply.",
      options:{Trim:"Yes",Join:"No"},selectedTargetIds:["left","up"],pickConstraint:{kind:"cplane"}});
    await vi.waitFor(()=>expect(f.paint).toHaveBeenLastCalledWith(ghost([horizontal,vertical,bridge],["left","up"])));
    expect(mode?.exactCurveConstruction?.dragToPick).toBe(true);
    const construction=mode!.exactCurveConstruction!;
    const pointer:Pt=[-1,-1,0];
    const preview=construction.preview(pointer);
    expect(preview).not.toBeNull();
    expect(preview!.guideLines).toHaveLength(2); // The actual arc comes from the native read.
    expect(preview!.guideLines.slice(0,2).every(g=>g.dashed)).toBe(true);
    expect(preview!.dimensionLabel).toMatch(/^R /);
    const radius=Math.max(1e-4,Math.min(8*0.9,Math.hypot(1,1)*Math.sin(Math.PI/4)));
    expect(preview!.dimensionLabel).toBe("R "+formatMeasurement(radius,1,"m"));
    construction.point(pointer);
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledTimes(1));
    expect(f.execute).toHaveBeenCalledWith(lease,{type:"curve_edit",edits:[{
      operation:"fillet_2d_directed",chart:frame,incoming:"left",outgoing:"up",
      connector:"connector",radius,extend:true,engineering:true}]});
    expect(f.setSession).toHaveBeenLastCalledWith(null);
  });

  it("requests an immediate oblique native preview and repaints an ordinary drag radius without committing early",async()=>{
    const a=line("a",xyz(3.17,4.21,12),-6,0),b=line("b",xyz(3.17,4.21,12),3,4);
    const f=interactiveFixture([hit(a,-1,4.21),hit(b,5,6)],a,b);
    f.start("Fillet","","m",frame);
    await vi.waitFor(()=>expect(f.peek).toHaveBeenCalledTimes(1));
    expect(f.session()?.centerArcPlane?.origin).toEqual([3.17,4.21,12]);
    const mode=f.session()!.exactCurveConstruction!;
    mode.hover!([2.6079,4.9043,12]);
    await vi.waitFor(()=>expect(f.peek).toHaveBeenCalledTimes(2));
    const edit=f.peek.mock.calls[1]![1].edits[0];
    expect(edit).toMatchObject({engineering:true,reverse_incoming:true});
    expect(f.execute).not.toHaveBeenCalled();
    mode.point([2.6079,4.9043,12]);
    await vi.waitFor(()=>expect(f.execute.mock.calls[0]?.[1].edits[0]).toEqual(edit));
  });

  it("enters interactive radius on the second line click (not preselected) and commits on point",async()=>{
    const f=interactiveFixture();
    f.start("Fillet","","m",frame);
    expect(f.session()).toBeNull();
    expect(await f.pick(hit(horizontal,-4,0))).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    expect(await f.pick(hit(vertical,0,5))).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    const construction=f.session()?.exactCurveConstruction;
    await vi.waitFor(()=>expect(f.paint).toHaveBeenLastCalledWith(ghost([horizontal,vertical,bridge],["left","up"])));
    expect(construction?.dragToPick).toBe(true);
    const pointer:Pt=[-2,-2,0];
    const preview=construction!.preview(pointer);
    expect(preview!.dimensionLabel).toMatch(/^R /);
    expect(preview!.guideLines).toHaveLength(2); // The actual arc comes from the native read.
    construction!.hover?.(pointer);
    construction!.point(pointer);
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledTimes(1));
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{
      operation:"fillet_2d_directed",incoming:"left",outgoing:"up",radius:expect.any(Number)}]});
    expect(f.setSession).toHaveBeenLastCalledWith(null);
  });
  it.each(["inline","between picks"])("uses the %s typed radius on the second actual line pick",async where=>{
    const f=interactiveFixture(),first=hit(horizontal,1,0),second=hit(vertical,0,-1);
    f.start("Fillet",where==="inline"?"_Radius=500mm":"","m",frame);
    await f.pick(first);
    if(where==="between picks")expect(f.text("Radius=500mm")).toBe(true);
    await f.hover(second);
    const preview=f.peek.mock.calls[0]![1];
    expect(preview.edits[0]).toMatchObject({incoming:"up",outgoing:"left",radius:.5});
    expect(f.paint).toHaveBeenLastCalledWith(ghost([horizontal,vertical,bridge],["up","left"]));
    expect(f.execute).not.toHaveBeenCalled();
    await f.pick(second);
    expect(f.execute.mock.calls).toEqual([[lease,preview]]);
    expect(f.setSession).not.toHaveBeenCalled();
    expect(f.finish()).toBe(false);
  });
  it("lets Dynamic explicitly switch a typed radius back to the existing drag flow",async()=>{
    const f=interactiveFixture();
    f.start("Fillet","Radius=.5m","m",frame);
    await f.pick(left);
    expect(f.text("_Dynamic")).toBe(true);
    await f.pick(up);
    const mode=f.session()!.exactCurveConstruction!;
    expect(mode.dragToPick).toBe(true);
    expect(f.execute).not.toHaveBeenCalled();
    mode.point([-1,1,0]);
    await vi.waitFor(()=>expect(f.session()).toBeNull());
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.calls[0]?.[1].edits[0]).toMatchObject({radius:Math.hypot(1,1)*Math.sin(Math.PI/4)});
  });
  it.each([
    [-4, 5, "left","up",{}],
    [-4,-1, "left","up",{reverse_outgoing:true}],
    [ 1, 5, "up","left",{reverse_incoming:true}],
    [ 1,-1, "up","left",{}],
  ] as const)("keeps the actual picked rays (%s,%s) for both preview and one native edit",async(x,y,incoming,outgoing,reverse)=>{
    const f=interactiveFixture();
    f.start("Fillet","","m",frame);
    await f.pick(hit(horizontal,x,0));
    await f.pick(hit(vertical,0,y));
    const c=f.session()!.exactCurveConstruction!;
    const pointer:Pt=[x>0?.25:-.25,y>0?.25:-.25,0];
    const guides=c.preview(pointer)!.guideLines;
    expect(Math.sign(guides[0]!.to[0])).toBe(Math.sign(x));
    expect(Math.sign(guides[1]!.to[1])).toBe(Math.sign(y));
    c.hover!(pointer);
    const expected={type:"curve_edit",edits:[{
      operation:"fillet_2d_directed",chart:frame,incoming,outgoing,connector:"connector",
      radius:Math.hypot(...pointer)*Math.sin(Math.PI/4),extend:true,engineering:true,...reverse,
    }]};
    await vi.waitFor(()=>expect(f.peek).toHaveBeenLastCalledWith(lease,expected));
    expect(f.execute).not.toHaveBeenCalled();
    c.point(pointer);
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledTimes(1));
    expect(f.execute).toHaveBeenCalledWith(lease,expected);
    expect(f.session()).toBeNull();
  });

  it("keeps an explicit radius unchanged on native preview refusal and lets the user correct it",async()=>{
    const f=interactiveFixture([left,up]);
    f.peek.mockResolvedValueOnce(undefined);
    f.execute.mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",message:"setback consumes or reverses an incident line"});
    f.start("Fillet","Radius=100000","mm",frame);
    const mode=f.session()!,c=mode.exactCurveConstruction!,pointer:Pt=[1,1,0];
    expect(mode.options.Radius).toBe("100000 mm");
    await vi.waitFor(()=>expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("100000 mm")));
    c.hover!(pointer);
    expect(c.preview(pointer)?.dimensionLabel).toBe("R 100000 mm");
    expect(f.peek).toHaveBeenCalledTimes(1);
    expect(f.peek.mock.calls[0]?.[1].edits[0]).toMatchObject({radius:100});
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
    c.point(pointer);
    await vi.waitFor(()=>expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("setback consumes")));
    expect(f.execute.mock.calls[0]?.[1].edits[0]).toMatchObject({radius:100});
    expect(f.session()).toBe(mode);
    c.text("Radius=.5m");
    await vi.waitFor(()=>expect(f.peek.mock.calls[1]?.[1].edits[0]).toMatchObject({radius:.5}));
    expect(f.finish()).toBe(true);
    await vi.waitFor(()=>expect(f.session()).toBeNull());
    expect(f.execute).toHaveBeenCalledTimes(2);
    expect(f.execute.mock.calls[1]?.[1].edits[0]).toMatchObject({radius:.5});
  });

  it("holds the newly typed radius until Drag, then confirms that pointer radius only once",async()=>{
    const f=interactiveFixture();
    f.start("Fillet","","m",frame);
    await f.pick(left);await f.pick(up);
    const c=f.session()!.exactCurveConstruction!,pointer:Pt=[-1,1,0];
    c.text("Radius=500mm");
    c.hover!(pointer);
    expect(c.preview(pointer)?.dimensionLabel).toBe("R 0.5 m");
    await vi.waitFor(()=>expect(f.peek.mock.calls[f.peek.mock.calls.length-1]?.[1].edits[0]).toMatchObject({radius:.5}));
    c.text("_Drag",pointer);
    c.hover!(pointer);
    expect(c.preview(pointer)?.dimensionLabel).toBe("R 1 m");
    await vi.waitFor(()=>expect(f.peek.mock.calls[f.peek.mock.calls.length-1]?.[1].edits[0]).toMatchObject({radius:Math.hypot(...pointer)*Math.sin(Math.PI/4)}));
    const last=f.peek.mock.calls[f.peek.mock.calls.length-1]?.[1];
    expect(f.execute).not.toHaveBeenCalled();
    c.point(pointer);c.finish!();c.text("");
    await vi.waitFor(()=>expect(f.session()).toBeNull());
    expect(f.execute.mock.calls).toEqual([[lease,last]]);
  });

  it("previews a bare typed radius without committing until the ordinary Enter",async()=>{
    const f=interactiveFixture([left,up]);
    f.start("Fillet","","m",frame);
    const c=f.session()!.exactCurveConstruction!;
    c.text("500mm");
    await vi.waitFor(()=>expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({radius:.5}));
    await vi.waitFor(()=>expect(f.paint).toHaveBeenLastCalledWith(ghost([horizontal,vertical,bridge],["left","up"])));
    expect(f.execute).not.toHaveBeenCalled();
    c.text("");
    await vi.waitFor(()=>expect(f.execute.mock.calls).toEqual([[lease,f.peek.mock.lastCall![1]]]));
  });

  it("command-line Escape clears the native radius preview through the session callback",async()=>{
    const f=interactiveFixture([left,up]);
    f.start("Fillet","","m",frame);
    const mode=f.session()!;
    await vi.waitFor(()=>expect(f.paint).toHaveBeenLastCalledWith(ghost([horizontal,vertical,bridge],["left","up"])));
    mode.exactDocumentCancel!();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.session()).toBeNull();
    expect(f.active()).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
    f.start("Fillet","","m",frame);
    mode.exactDocumentCancel!();
    expect(f.active()).toBe(true);
    f.cancel(false);
  });

  it("accepts empty command-line Enter in radius capture without a viewport click",async()=>{
    const f=interactiveFixture([left,up]);
    f.start("Fillet","Radius=.5m","m",frame);
    f.session()!.exactCurveConstruction!.text("");
    await vi.waitFor(()=>expect(f.session()).toBeNull());
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.calls[0]?.[1].edits[0]).toMatchObject({radius:.5});
  });

});

describe("picked corner units and diagnostics",()=>{
  it("displays project units without changing the metre default or parsed value",async()=>{
    const f=fixture();
    f.start("Fillet","","mm",frame);
    expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("Radius=2000 mm"));
    f.text("500");
    expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("Radius=500 mm"));
    await f.pick(left);await f.pick(up);
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{radius:.5}]});
    f.start("Chamfer","Distances=250,0.5m","mm",frame);
    expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("Distances=250 mm,500 mm"));
    await f.pick(left);await f.pick(up);
    expect(f.execute.mock.calls[1]?.[1]).toMatchObject({edits:[{first_setback:.25,second_setback:.5}]});
  });
  it.each([
    ["two distinct lines",horizontal,left],
    ["do not meet",line("up",xyz(0,0,1),3,3),up],
    ["parallel",line("up",xyz(0,2),8,0),up],
    ["degenerate",line("up",xyz(0,0),0,0),up],
    ["retained side",vertical,hit(vertical,0,0)],
  ])("reports %s rather than a generic corner refusal",async(reason,b,second)=>{
    const f=fixture(horizontal,b);
    f.start("Fillet","500mm","mm",frame);
    await f.pick(left);await f.hover(second);await f.pick(second);
    expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining(reason));
    expect(f.execute).not.toHaveBeenCalled();expect(f.peek).not.toHaveBeenCalled();
  });
  it("reports the actual native rejection details without claiming a change",async()=>{
    const f=fixture();
    f.execute.mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",message:"line endpoints do not lie in the chart"} as Awaited<ReturnType<typeof f.execute>>);
    f.start("Fillet","500","mm",frame);await f.pick(left);await f.pick(up);
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("line endpoints do not lie in the chart"));
    expect(f.active()).toBe(true);
  });
});

describe("native corner rejection transport",()=>{
  it("preserves bounded same-revision detail but never reports an uncertain write as rejected",async()=>{
    let current:ExactAuthoringLeaseV2|undefined,unknown=false;
    const detail="unsupported degeneracy: setback consumes or reverses an incident line";
    const controller=createExactAuthoringV2({
      documentId:lease.documentId,chordTolerance:.001,
      client:{send:async(input)=>{
        const q=JSON.parse(input);
        const base={protocolVersion:2,documentId:lease.documentId,revision:0};
        const raw=q.op==="execute"?{...base,ok:false,revision:unknown?1:0,
          error:{code:"geometryRejected",message:"\n"+detail+"\u007f "}}:
          {...base,ok:true,result:{op:q.op,views:[]}};
        return {kind:"reply",output:JSON.stringify(raw)};
      }},
      project:(_reply,binding)=>binding,
      publish:(projection,binding)=>{current=binding;return projection===binding;},
      leaseOwner:{current:()=>current,holdAuthoring:()=>true,releaseAuthoring:()=>{}},
    });
    expect(await controller.open()).toMatchObject({kind:"published",revision:0});
    const command={type:"curve_edit",edits:[]};
    expect(await controller.execute(current!,command)).toEqual({kind:"rejected",code:"geometryRejected",message:detail});
    expect(controller.canSave()).toBe(true);expect(current?.revision).toBe(0);
    unknown=true;
    expect(await controller.execute(current!,command)).toMatchObject({kind:"quarantined",write:"unknown"});
    expect(controller.canSave()).toBe(false);expect(current?.revision).toBe(0);
  });
});

describe("picked native circular fillet",()=>{
  const arc=(entityId:string):KernelCurveRenderCacheV2=>({
    entityId,representation:"conic_polyline",
    // Rendering placement is neither the authored plane nor the centre.
    placement:{...frame,origin:xyz(90,80,70)},positions:[[0,0,0],[1,1,1]],
  });
  const a=arc("arc-a"),b=arc("arc-b"),connector=arc("connector");
  it("undoes an unsupported first conic pick without restarting or losing the radius",async()=>{
    type Ports=Parameters<typeof createExactCornerToolV2>[0];
    const circle=arc("circle"),sources=new Map([horizontal,circle,b].map(cache=>[cache.entityId,cache]));
    const execute=vi.fn<Ports["execute"]>()
      .mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",message:"expected a straight line or an open circular arc"})
      .mockResolvedValueOnce({kind:"published"});
    const peek=vi.fn<Ports["peek"]>(async(_,cmd)=>draftCurves(cmd,horizontal,b,connector));
    const report=vi.fn();
    const f=createExactCornerToolV2({current:()=>lease,resolve:p=>sources.get(p.entityId),mintId:()=>connector.entityId,
      execute,peek,paint:vi.fn(draw),report,session:()=>null,setSession:vi.fn()});
    const second=hit(b,2,6,13);
    f.start("Fillet","Radius=250mm","m",frame);
    await f.pick(hit(circle,1,1));await f.pick(second);
    expect(report).toHaveBeenLastCalledWith("error",expect.stringContaining("open circular arc"));
    expect(f.text("_U")).toBe(true);
    expect(report).toHaveBeenLastCalledWith("info",expect.stringContaining("first line or circular arc"));
    await f.pick(left);await f.hover(second);
    const native=peek.mock.lastCall![1];
    expect(native.edits[0]).toMatchObject({incoming:"left",outgoing:"arc-b",radius:.25});
    await f.pick(second);
    expect(execute.mock.calls[1]).toEqual([lease,native]);
    expect(f.active()).toBe(false);
  });
  const dragFixture=(first:KernelCurveRenderCacheV2)=>{
    let session:InteractiveSessionState|null=null;
    type Ports=Parameters<typeof createExactCornerToolV2>[0];
    const keepA=hit(first,-4,0,7),keepB=hit(b,4,0,7),paint=vi.fn(draw);
    const peek=vi.fn<Ports["peek"]>(async(_,cmd)=>draftCurves(cmd,first,b,connector));
    const execute=vi.fn<Ports["execute"]>(async()=>({kind:"published"}));
    const f=createExactCornerToolV2({current:()=>lease,resolve:p=>p.entityId===first.entityId?first:b,
      mintId:()=>connector.entityId,execute,peek,paint,report:vi.fn(),session:()=>session,setSession:s=>{session=s;}});
    return {f,keepA,keepB,execute,peek,paint,session:()=>session};
  };
  it.each([horizontal,a])("waits for the explicit native radius drag after both retained picks: $representation",async first=>{
    const x=dragFixture(first);
    x.f.start("Fillet","Radius=1m","m",frame);
    await x.f.pick(x.keepA);
    expect(x.f.text("_Drag")).toBe(true);
    await x.f.pick(x.keepB);
    expect(x.execute).not.toHaveBeenCalled();
    const mode=x.session()!,drag=mode.exactCurveConstruction!;
    expect(mode.centerArcPlane?.origin).toEqual([4,0,7]);
    await vi.waitFor(()=>expect(x.peek.mock.lastCall?.[1].edits[0]).toMatchObject({radius:1}));
    drag.hover?.([4.25,3,7]); // Perpendicular movement does not affect radius.
    await vi.waitFor(()=>expect(x.peek.mock.lastCall?.[1].edits[0]).toMatchObject({
      radius:1.25,retained_picks:[x.keepA.point,x.keepB.point],
    }));
    await vi.waitFor(()=>expect(x.paint).toHaveBeenLastCalledWith(ghost([first,b,connector],[first.entityId,b.entityId])));
    expect(drag.preview([4.25,3,7])).toMatchObject({curves:[],dimensionLabel:"R 1.25 m"});
    expect(x.execute).not.toHaveBeenCalled();
    const click=first.representation==="line";
    if(click)drag.point([4.5,3,7]);
    drag.finish?.(); // Enter takes the latest hover radius when not already clicking.
    await vi.waitFor(()=>expect(x.execute).toHaveBeenCalledTimes(1));
    expect(x.execute.mock.lastCall?.[1].edits[0]).toMatchObject({
      radius:click?1.5:1.25,retained_picks:[x.keepA.point,x.keepB.point],
    });
    expect(x.session()).toBe(null);
  });
  it("undoes the second conic pick, switches to a typed radius, and cancels without writes",async()=>{
    const x=dragFixture(a);
    expect(x.f.start("Fillet","_Drag","m",frame)).toBe(true);
    await x.f.pick(x.keepA);await x.f.pick(x.keepB);
    const retired=x.session()?.exactCurveConstruction;
    expect(retired).toBeDefined();
    expect(x.f.text("_U")).toBe(true);
    expect(x.session()).toBe(null);
    await x.f.pick(x.keepB);
    const mode=x.session()!,drag=mode.exactCurveConstruction!;
    retired?.finish?.(); // A late callback from before U cannot confirm the new capture.
    expect(x.execute).not.toHaveBeenCalled();
    drag.text("_Radius=250mm");
    drag.hover?.([6,0,7]);
    await vi.waitFor(()=>expect(x.peek.mock.lastCall?.[1].edits[0]).toMatchObject({radius:.25}));
    expect(drag.preview([6,0,7])).toMatchObject({dimensionLabel:"R 0.25 m"});
    drag.text("_Drag",[6,0,7]);
    drag.hover?.([6.25,0,7]);
    await vi.waitFor(()=>expect(x.peek.mock.lastCall?.[1].edits[0]).toMatchObject({radius:.5}));
    expect(x.execute).not.toHaveBeenCalled();
    x.f.cancel();drag.finish?.();
    expect(x.session()).toBe(null);
    expect(x.paint).toHaveBeenLastCalledWith(undefined);
    expect(x.execute).not.toHaveBeenCalled();
  });
  it("also accepts the default conic radius with no third pick",async()=>{
    const x=dragFixture(a);
    x.f.start("Fillet","","m",frame);
    await x.f.pick(x.keepA);await x.f.pick(x.keepB);
    expect(x.session()).toBe(null);
    expect(x.execute).toHaveBeenCalledTimes(1);
  });
  it.each([[horizontal,b],[a,vertical],[a,b]])(
    "uses original ordered world hits and a single click (%#)", async (first,second)=>{
      type Ports=Parameters<typeof createExactCornerToolV2>[0];
      const sources=new Map([[first.entityId,first],[second.entityId,second]]);
      const execute=vi.fn<Ports["execute"]>(async()=>({kind:"published"}));
      const peek=vi.fn<Ports["peek"]>(async(_,cmd)=>draftCurves(cmd,first,second,connector));
      const paint=vi.fn(draw), setSession=vi.fn();
      const f=createExactCornerToolV2({current:()=>lease,resolve:p=>sources.get(p.entityId),mintId:()=>connector.entityId,
        execute,peek,paint,report:vi.fn(),selected:()=>[hit(first,0,0).pick,hit(second,0,0).pick],
        session:()=>null,setSession});
      const keepA=hit(first,-4,7,12),hoverB=hit(second,2,6,13),keepB=hit(second,3,5,14);
      f.start("Fillet","Radius=1m","m",frame);
      await f.hover(hoverB);
      expect(peek).not.toHaveBeenCalled(); // Preselection is not a guessed arc side.
      await f.pick(keepA);
      expect(f.text("_Radius=250mm")).toBe(true);
      await f.hover(hoverB);
      expect(peek).toHaveBeenLastCalledWith(lease,{type:"curve_edit",edits:[{
        operation:"fillet_2d_directed",incoming:first.entityId,outgoing:second.entityId,connector:connector.entityId,
        chart:frame,extend:false,radius:.25,retained_picks:[keepA.point,hoverB.point],
      }]});
      expect(paint).toHaveBeenLastCalledWith(ghost([first,second,connector],[first.entityId,second.entityId]));
      expect(execute).not.toHaveBeenCalled();
      await f.pick(keepB);
      expect(execute.mock.calls).toEqual([[lease,{type:"curve_edit",edits:[{
        operation:"fillet_2d_directed",incoming:first.entityId,outgoing:second.entityId,connector:connector.entityId,
        chart:frame,extend:false,radius:.25,retained_picks:[keepA.point,keepB.point],
      }]}]]);
      expect(peek.mock.lastCall).toEqual(execute.mock.lastCall);
      expect(peek.mock.invocationCallOrder[peek.mock.invocationCallOrder.length-1]!).toBeLessThan(execute.mock.invocationCallOrder[0]!);
      expect(setSession).not.toHaveBeenCalled();
      expect(f.finish()).toBe(false);
    },
  );
});

it.each([["left","up"],["left"],["left","other"]])(
  "only paints a joined native receipt with both selected operand retirements (%s)",
  async (...removed)=>{
    const sent:any[]=[];
    let current:ExactAuthoringLeaseV2|undefined, held=false;
    const controller=createExactAuthoringV2({
      documentId:lease.documentId,chordTolerance:.001,
      client:{async send(raw){
        const request=JSON.parse(raw);sent.push(request);
        const reply=(result:unknown)=>({kind:"reply" as const,output:JSON.stringify({
          ok:true,protocolVersion:2,documentId:lease.documentId,revision:0,result,
        })});
        const executed=(output:unknown)=>reply({op:"execute",reply:{base_revision:0,revision:0,output}});
        if(request.op==="open")return reply({op:"open"});
        if(request.op==="read")return reply({op:"read",views:request.previewLease
          ?[{entityId:"connector",display:{kind:"curve",status:"ready"}}]:[]});
        if(request.command.type==="preview")return executed({kind:"preview",
          change:{upserted:["connector"],removed},lease:{owner:"connector",session:"native",base_revision:0,generation:1}});
        if(request.command.type==="cancel_preview")return executed({kind:"preview_cancelled"});
        throw Error("unexpected native request");
      }},
      project:(_data,binding)=>binding,
      publish:(view,binding)=>{current=binding;return view===binding;},
      leaseOwner:{current:()=>current,holdAuthoring:()=>{held=true;return true;},releaseAuthoring:()=>{held=false;}},
    });
    await controller.open();
    const cmd={type:"curve_edit",edits:[{operation:"fillet_2d_directed",incoming:"left",outgoing:"up",
      connector:"connector",chart:frame,extend:true,radius:.5,engineering:true,join:true}]} as const;
    const result=await controller.peekM2(current!,cmd);
    if(removed.includes("up")){
      expect(result).toMatchObject({kind:"projection"});
      expect(sent.slice(2)).toMatchObject([{op:"execute",command:{type:"preview",edit:cmd}},
        {op:"read",entityId:"connector",previewLease:{generation:1}},
        {op:"execute",command:{type:"cancel_preview"}}]);
    }else{
      expect(result).toEqual({kind:"rejected",code:"invalidPreviewTarget"});
      expect(sent.slice(2)).toMatchObject([{op:"execute",command:{type:"preview",edit:cmd}},
        {op:"execute",command:{type:"cancel_preview"}}]);
    }
    expect(held).toBe(false);
    expect(current?.revision).toBe(0);
  },
);
