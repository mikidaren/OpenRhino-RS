import {describe,expect,it,vi} from "vitest";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {createExactCornerToolV2} from "./exactCornerToolV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {formatMeasurement} from "../core/measurement";
import type {KernelLineRenderCacheV2} from "./kernelReadProjectionV2";

type Pt=[number,number,number];
const xyz=(x:number,y:number,z=0)=>({x,y,z});
const frame={origin:xyz(0,0),x_axis:xyz(1,0),y_axis:xyz(0,1),normal:xyz(0,0,1)};
const lease={documentId:"exact",revision:8};
const line=(id:string,start:ReturnType<typeof xyz>,dx:number,dy:number):KernelLineRenderCacheV2=>
  ({entityId:id,representation:"line",placement:{...frame,origin:start},positions:[[0,0,0],[dx,dy,0]]});
const horizontal=line("left",xyz(-8,0),10,0), vertical=line("up",xyz(0,-2),0,10);
const hit=(cache:KernelLineRenderCacheV2,x:number,y:number)=>({pick:{...lease,kind:"curve" as const,entityId:cache.entityId},point:xyz(x,y)});
const left=hit(horizontal,-4,0),up=hit(vertical,0,5);
const fixture=(a=horizontal,b=vertical)=>{
  const caches=new Map([[a.entityId,a],[b.entityId,b]]);
  type Ports=Parameters<typeof createExactCornerToolV2>[0];
  const execute=vi.fn<Ports["execute"]>(async()=>({kind:"published"})), peek=vi.fn<Ports["peek"]>(async()=>({cache:a})), paint=vi.fn(),report=vi.fn();
  const f=createExactCornerToolV2({current:()=>lease,resolve:p=>caches.get(p.entityId),mintId:()=>"connector",execute,peek,paint,report});
  return {...f,execute,peek,paint,report};
};

describe("exact picked corner",()=>{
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
    expect(f.peek).toHaveBeenCalledWith(lease,"connector",cmd);
    expect(f.paint).toHaveBeenLastCalledWith({lease,cache:a});
    expect(f.execute).not.toHaveBeenCalled();
    expect(await f.pick(up)).toBe(true);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(lease,cmd);
    expect(f.finish()).toBe(false);
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });

  it("actually changes retained direction by exchanging the native inputs only when valid",async()=>{
    const first=line("left",xyz(-8,0),10,0), second=line("up",xyz(0,-8),0,10);
    const f=fixture(first,second);
    f.start("Chamfer","Distances=30cm,1m","m",frame);
    await f.pick(hit(first,1,0));
    await f.pick(hit(second,0,-5));
    expect(f.execute.mock.calls[0]?.[1]).toMatchObject({edits:[{operation:"chamfer_2d_directed",incoming:"up",outgoing:"left",
      first_setback:1,second_setback:.3}]});
  });
  it("preserves both far ends when both lines begin at the same corner",async()=>{
    const a=line("left",xyz(0,0),-4,0), b=line("up",xyz(0,0),0,5);
    const f=fixture(a,b);f.start("Fillet","Radius=.5","m",frame);
    await f.pick(hit(a,-2,0));await f.pick(hit(b,0,3));
    expect(f.execute.mock.calls[0]?.[1].edits[0]).toMatchObject({
      incoming:"up",outgoing:"left",reverse_incoming:true,radius:.5});
  });

  it("refuses unsupported Join=Yes or Trim=No without substituting another result",async()=>{
    const f=fixture();
    f.start("Fillet","Radius=.5","m",frame);
    await f.pick(left);
    f.text("Join=Yes");
    await f.hover(up);await f.pick(up);
    f.text("Join=No Trim=No");await f.pick(up);
    expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    f.text("Trim=Yes");await f.pick(up);
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("does not accept a new radius after the second click while a hover lease retires",async()=>{
    const f=fixture();
    let release=()=>{};
    f.peek.mockImplementationOnce(()=>new Promise(done=>{release=()=>done({cache:horizontal});}));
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
    const peek=vi.fn<Ports["peek"]>(async()=>({cache:horizontal}));
    const paint=vi.fn(),report=vi.fn();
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
    await vi.waitFor(()=>expect(f.paint).toHaveBeenLastCalledWith({lease,cache:horizontal}));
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
    const edit=f.peek.mock.calls[1]![2].edits[0];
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
    await vi.waitFor(()=>expect(f.paint).toHaveBeenLastCalledWith({lease,cache:horizontal}));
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
