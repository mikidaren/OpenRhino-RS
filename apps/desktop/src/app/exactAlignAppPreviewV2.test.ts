import {describe,expect,it,vi} from "vitest";
import {createExactAlignAppToolV2,type ExactAlignAppPortsV2} from "./exactAlignAppToolV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {AlignCommandV2} from "./exactAlignToolV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {CPlaneState} from "../viewport/cplane";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import {m2PreviewIds,m2PreviewPlan,m2PreviewRows} from "./m2PreviewV2";
import type {SplitPreviewPortV2} from "./splitResultPreviewV2";

function fixture(cplane:CPlaneState=WORLD_TOP_CPLANE,count=2) {
  const lease={documentId:"Align",revision:4},owner={};
  const frame={...lease,owner,cplane,viewportGeneration:7};
  const placement={origin:{x:1,y:-2,z:3},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const view:KernelReadProjectionV2={...lease,caches:[],curveCaches:count>2?Array.from({length:count},(_,i)=>({entityId:"root-"+i,placement,representation:"line" as const,positions:[[0,0,0],[3,0,0]] as const })) : [
    {entityId:"a",placement,representation:"line",positions:[[0,0,0],[3,0,0]]},
    {entityId:"b",placement:{...placement,origin:{x:5,y:2,z:3}},representation:"line",positions:[[0,0,0],[3,0,0]]},
  ],unavailable:[],undoDepth:4,redoDepth:0};
  const binding=bindKernelViewportV2(view,()=>lease);
  const curves=view.curveCaches!.map(c=>({kind:"curve" as const,entityId:c.entityId,...lease}));
  for(const p of curves)expect(binding.mintCurveAuthority(p,()=>true)).toBe(true);
  let s:InteractiveSessionState|null=null;
  const peek=vi.fn<SplitPreviewPortV2["peek"]>(async(l,cmd)=>{
    const a=cmd as AlignCommandV2;
    return {lease:l,bodies:[],points:[],curves:view.curveCaches!.map(c=>({
      ...c,placement:{...c.placement,origin:{...c.placement.origin,x:a.transform.kind==="align"?a.transform.world_coordinate:2}},
    }))};
  });
  const paint=vi.fn<SplitPreviewPortV2["paint"]>();
  const execute=vi.fn<ExactAlignAppPortsV2["execute"]>(async()=>({kind:"published" as const,revision:5}));
  const ports:ExactAlignAppPortsV2={
    readFrame:()=>frame,read:()=>({binding,selection:{view,group:{bodies:[],curves}},frame,units:"mm"}),
    readSession:()=>s,setSession:next=>{s=next;},observe:()=>()=>{},
    alignPreview:{peek,paint},execute,report:vi.fn(),
  };
  const tool=createExactAlignAppToolV2(()=>ports);
  const last=()=>paint.mock.lastCall?.[0];
  return {peek,paint,execute,tool,last,ports,get session(){return s;},
    start(mode="Left"){tool.start();tool.text("");tool.text(mode);expect(s?.exactCurveConstruction).toBeDefined();},
    choose(point:[number,number,number]){s!.exactDocumentPoint!(point,{session:s!,frame:s!.viewportPointFrame!,generation:7});}};
}

describe("Align native preview through its ordinary workbench",()=>{
  it("keeps the guide, paints real candidate caches, and reuses the exact drawn frame for one physical click",async()=>{
    const f=fixture();f.start();
    const reference=[-3,1,0] as [number,number,number],mode=f.session!.exactCurveConstruction!;
    expect(mode.preview(reference)?.guideLines).toHaveLength(1);
    mode.hover!(reference);
    await vi.waitFor(()=>expect(f.last()?.curves).toHaveLength(2));
    expect(f.last()?.curves.map(c=>c.placement.origin.x)).toEqual([-3,-3]);
    expect(f.execute).not.toHaveBeenCalled();
    f.last()!.rendered!();
    f.choose(reference);f.choose(reference);
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.peek).toHaveBeenCalledOnce();
    expect(f.execute.mock.calls[0]![1]).toEqual(f.peek.mock.calls[0]![1]);
  });

  it("retires an old hover frame and stages the final click before a single write",async()=>{
    const f=fixture();f.start();f.session!.exactCurveConstruction!.hover!([2,0,0]);
    await vi.waitFor(()=>expect(f.last()?.curves[0]?.placement.origin.x).toBe(2));
    const old=f.last()!;
    f.choose([-1,0,0]);old.rendered!();
    await vi.waitFor(()=>expect(f.last()?.curves[0]?.placement.origin.x).toBe(-1));
    expect(f.execute).not.toHaveBeenCalled();
    f.last()!.rendered!();
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.execute.mock.calls[0]![1]).toEqual(f.peek.mock.lastCall![1]);
  });

  it("uses the active elevation and document-unit text, accepting a genuine offscreen opportunity",async()=>{
    const f=fixture(WORLD_FRONT_CPLANE);f.start("Top");
    f.tool.text("2000,5000");
    await vi.waitFor(()=>expect(f.last()?.frameUnavailable).toBeTypeOf("function"));
    expect(f.execute).not.toHaveBeenCalled();
    f.last()!.frameUnavailable!();
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.execute.mock.calls[0]![1]).toMatchObject({transform:{kind:"align",world_axis:"z",world_coordinate:5}});
    expect(f.execute.mock.calls[0]![1]).toEqual(f.peek.mock.lastCall![1]);
  });

  it("cancels an accepted but unpainted reference without a write",async()=>{
    const f=fixture();f.start();f.choose([3,0,0]);
    await vi.waitFor(()=>expect(f.last()?.rendered).toBeTypeOf("function"));
    const abandoned=f.last()!;
    f.tool.cancel();abandoned.rendered!();
    expect(f.session).toBeNull();await Promise.resolve();
    expect(f.execute).not.toHaveBeenCalled();
  });

  it("uses the tilted captured axes in preview and final authoring",async()=>{
    const f=fixture({name:"Roof",origin:[4,1,2],xAxis:[.6,0,.8],yAxis:[0,1,0]});
    f.start();f.choose([7,4,6]);
    await vi.waitFor(()=>expect(f.last()?.rendered).toBeTypeOf("function"));
    f.last()!.rendered!();
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.execute.mock.calls[0]![1]).toMatchObject({transform:{kind:"align_along",
      world_reference:{x:7,y:4,z:6},world_direction:{x:.6,y:0,z:.8},anchor:"min"}});
    expect(f.execute.mock.calls[0]![1]).toEqual(f.peek.mock.lastCall![1]);
  });
});

// Exercise the real wire plan with a stationary source omitted by Rust.
it.each(["align","align_along"])("accepts only changed selected IDs in a native %s receipt",kind=>{
  const plan=m2PreviewPlan({type:"transform_batch",targets:[{kind:"entity",id:"line"},{kind:"entity",id:"still"}],transform:{kind}})!;
  expect(m2PreviewIds(plan,{upserted:["line"],removed:[]})).toEqual(["line"]);
  expect(m2PreviewIds(plan,{upserted:["unselected"],removed:[]})).toBeUndefined();
  expect(m2PreviewRows(plan,["line"],[{entityId:"line",display:{status:"ready",kind:"curve"}}])).toBe(true);
});


it("keeps the geometric Align guide and one confirmed root batch above the actual M2 preview window",async()=>{
  const f=fixture(WORLD_TOP_CPLANE,1024);f.start();const p=[-3,1,0] as [number,number,number];
  const mode=f.session!.exactCurveConstruction!;
  expect(mode.preview(p)?.guideLines).toHaveLength(1);
  mode.hover!(p);
  await Promise.resolve();
  expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  f.choose(p);await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
  expect(f.peek).not.toHaveBeenCalled();
  expect((f.execute.mock.calls[0]![1] as AlignCommandV2).targets).toHaveLength(1024);
});
