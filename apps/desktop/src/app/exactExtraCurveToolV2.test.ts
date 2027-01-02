import { describe, expect, it, vi } from "vitest";
import { createExactExtraCurveToolV2, isExtraCurveCommandV2 } from "./exactExtraCurveToolV2";
import { m2PreviewPlan } from "./m2PreviewV2";
import { isM2EditV2 } from "./m2NamesV2";
import type { M2Ghost, M2ToolPorts } from "./m2ToolPortsV2";
import type { KernelDisplayPlacementV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { PreviewFrameV2 } from "./splitResultPreviewV2";
import { captureExactLayerCreationV2 } from "./exactLayerCreationV2";

const chart: KernelDisplayPlacementV2 = {
  origin: { x: 0, y: 0, z: 0 },
  x_axis: { x: 1, y: 0, z: 0 },
  y_axis: { x: 0, y: 1, z: 0 },
  normal: { x: 0, y: 0, z: 1 },
};

function makePorts() {
  const lease = { documentId: "doc-1", revision: 1 };
  let session: ReturnType<M2ToolPorts["session"]> = null;
  const peek = vi.fn(async () => ({ lease, bodies: [], curves: [], points: [] }));
  const paint = vi.fn();
  const execute = vi.fn(async () => ({ kind: "published" }));
  const report = vi.fn();
  const clear = vi.fn();
  const ports: M2ToolPorts = {
    current: () => lease,
    selected: () => [],
    clear,
    mint: () => "ec-1",
    session: () => session,
    setSession: (s) => { session = s; },
    peek,
    paint,
    execute,
    report,
  };
  return { ports, peek, paint, execute, report, clear, getSession: () => session };
}

describe("exactExtraCurveToolV2", () => {
  it("registers all 17 Wave 4A exact curve commands", () => {
    const all = [
      "BlendCrv", "ArcBlend", "Match", "Connect", "ChangeDegree", "SimplifyCrv",
      "ProjectToCPlane", "TweenCurves", "OffsetMultiple", "Crv2View",
      "DupEdge", "DupBorder", "Reverse", "FitCrv", "Fair", "SubCrv", "CurveBoolean",
    ];
    for (const name of all) {
      expect(isExtraCurveCommandV2(name)).toBe(true);
      expect(isM2EditV2(name, "")).toBe(true);
    }
    expect(isExtraCurveCommandV2("Box")).toBe(false);
  });

  it("recognizes extra_curve_op in m2PreviewPlan", () => {
    const plan = m2PreviewPlan({
      type: "extra_curve_op",
      output_prefix: "ec-1",
      op: { op: "blend_crv", a: "c1", b: "c2" },
    });
    expect(plan).toBeDefined();
    expect(plan?.kind).toBe("curve");
    expect(plan?.owner).toBe("ec-1");
    expect(plan?.outputs(["ec-1_1"], [])).toBe(true);
  });

  it("drives BlendCrv pick -> live preview -> option toggle -> commit", async () => {
    const { ports, peek, paint, execute, clear, getSession } = makePorts();
    const tool = createExactExtraCurveToolV2(ports, () => undefined);
    expect(tool.start("BlendCrv", "", "m", chart)).toBe(true);
    expect(tool.active()).toBe(true);

    tool.pick({ kind: "curve", id: "c1", owns: () => true } as never);
    expect(getSession()?.canFinishWithEnter).toBe(false);
    tool.pick({ kind: "curve", id: "c2", owns: () => true } as never);
    expect(getSession()?.canFinishWithEnter).toBe(true);

    await Promise.resolve();
    expect(peek).toHaveBeenCalledTimes(1);
    expect(tool.text("G2")).toBe(true);
    expect(getSession()?.options.Continuity).toBe("G2");

    await tool.finish();
    expect(execute).toHaveBeenCalledTimes(1);
    expect(clear).toHaveBeenCalledTimes(1);
    expect(paint).toHaveBeenLastCalledWith(undefined);
    expect(tool.active()).toBe(false);
  });

  it("supports bare numeric option input for OffsetMultiple and ChangeDegree", () => {
    const { ports, getSession } = makePorts();
    const tool = createExactExtraCurveToolV2(ports, () => undefined);
    tool.start("OffsetMultiple", "", "m", chart);
    expect(tool.text("2.5")).toBe(true);
    expect(getSession()?.options.Distance).toContain("2.5");
    tool.cancel(false);

    tool.start("ChangeDegree", "", "m", chart);
    expect(tool.text("5")).toBe(true);
    expect(getSession()?.options.Degree).toBe("5");
    tool.cancel(false);
  });

  it.each(["mm","in"] as const)("ChangeDegree treats typed integers as dimensionless in %s", unit=>{
    const {ports,getSession}=makePorts();
    const tool=createExactExtraCurveToolV2(ports,()=>undefined);
    tool.start("ChangeDegree","",unit,chart);
    expect(tool.text("4")).toBe(true);
    expect(getSession()?.options.Degree).toBe("4");
    expect(tool.text("4mm")).toBe(false);
    expect(getSession()?.options.Degree).toBe("4");
    expect(tool.text("Degree=5")).toBe(true);
    expect(getSession()?.options.Degree).toBe("5");
  });
});

describe("CrvSeam",()=>{
  const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
  const source={kind:"curve" as const,id:"loop",owns:()=>true};
  const cmd=(op:Record<string,unknown>)=>({type:"extra_curve_op",output_prefix:"ec-1",op});
  it("takes preselection, previews unitless seam fractions, and updates only on Enter",async()=>{
    const f=makePorts();
    f.ports.selected=()=>[source];
    const tool=createExactExtraCurveToolV2(f.ports,()=>undefined);
    expect(tool.start("CrvSeam","","mm",chart)).toBe(true);
    expect(tool.text("0.25")).toBe(true);
    await tick();
    const c=cmd({op:"crv_seam",source:"loop",fraction:0.25});
    expect(f.peek).toHaveBeenCalledWith(f.ports.current(),c);
    expect(f.execute).not.toHaveBeenCalled();
    await tool.finish();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),c);
  });
  it("waits for the outstanding native peek before Enter publishes the staged point",async()=>{
    const f=makePorts();
    f.ports.selected=()=>[source];
    const tool=createExactExtraCurveToolV2(f.ports,()=>undefined);
    let release=()=>{};
    f.peek.mockImplementationOnce(async()=>new Promise(resolve=>{
      release=()=>resolve({lease:f.ports.current()!,bodies:[],curves:[],points:[]});
    }));
    expect(tool.start("CrvSeam","","m",chart)).toBe(true);
    await tick();
    f.getSession()?.exactCurveConstruction?.point([0,2,3]);
    const finished=tool.finish();
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    release();
    await finished;
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),cmd({op:"crv_seam_at_point",source:"loop",point:{x:0,y:2,z:3}}));
  });
  function withNativeSeam() {
    const f=makePorts();
    f.ports.selected=()=>[source];
    const curved=(fraction:number):M2Ghost=>({
      lease:f.ports.current()!,bodies:[],points:[],
      curves:[{entityId:"loop",placement:chart,representation:"conic_polyline",positions:[[fraction,0,0],[0,1,0],[fraction,0,0]]}],
    });
    f.ports.peek=vi.fn(async (_l,c)=>{
      const op=c.op as {fraction?:number;point?:{x:number}};
      return curved(op.fraction??op.point!.x);
    });
    const tool=createExactExtraCurveToolV2(f.ports,()=>undefined);
    const frame=()=>f.paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    return {f,tool,frame};
  }
  it("finalizes the exact native preview once after fast Enter and not on a superseded hover draw",async()=>{
    const {f,tool,frame}=withNativeSeam();
    tool.start("CrvSeam","0.25","m",chart);
    await tick();
    const state=f.getSession()?.exactCurveConstruction;
    state?.hover?.([0.5,0,0]);await tick();
    const old=frame();
    state?.point([0.75,0,0]);
    const finish=tool.finish();
    expect(await tool.finish()).toBe(false);
    old.rendered?.();
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    expect(frame().curves[0].positions[0]).toEqual([0.75,0,0]);
    expect(frame().curveSeam).toBe("loop");
    frame().rendered?.();
    expect(await finish).toBe(true);
    const c=cmd({op:"crv_seam_at_point",source:"loop",point:{x:0.75,y:0,z:0}});
    expect(vi.mocked(f.ports.peek).mock.calls.filter(([,x])=>JSON.stringify(x)===JSON.stringify(c))).toHaveLength(1);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),c);
  });
  it("reuses the already drawn exact seam when the user clicks its station and presses Enter",async()=>{
    const {f,tool,frame}=withNativeSeam();
    tool.start("CrvSeam","","m",chart);await tick();
    const point:[number,number,number]=[0.25,0,0];
    f.getSession()?.exactCurveConstruction?.hover?.(point);await tick();
    frame().rendered?.();
    f.getSession()?.exactCurveConstruction?.point(point);
    expect(await tool.finish()).toBe(true);
    expect(f.ports.peek).toHaveBeenCalledTimes(2);
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("lets a completed frame opportunity proceed offscreen, but Escape retires a still-pending frame",async()=>{
    const {f,tool,frame}=withNativeSeam();
    tool.start("CrvSeam","0.25","m",chart);
    const offscreen=tool.finish();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    frame().frameUnavailable?.();
    expect(await offscreen).toBe(true);
    expect(f.execute).toHaveBeenCalledTimes(1);
    tool.start("CrvSeam","0.5","m",chart);
    const pending=tool.finish();await tick();
    expect(tool.cancel(false)).toBe(true);
    expect(await pending).toBe(false);
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("shares the scratch peek lane when a user cancels CrvSeam and immediately starts another curve tool",async()=>{
    const {f,tool}=withNativeSeam();
    const peek=vi.mocked(f.ports.peek);
    let release=()=>{};
    peek.mockImplementationOnce(async()=>new Promise(resolve=>{
      release=()=>resolve({lease:f.ports.current()!,curves:[],points:[],bodies:[]});
    }));
    tool.start("CrvSeam","0.25","m",chart);await tick();
    expect(peek).toHaveBeenCalledTimes(1);
    tool.cancel(false);
    tool.start("Reverse","","m",chart);await tick();
    expect(peek).toHaveBeenCalledTimes(1);
    release();await tick();
    expect(peek).toHaveBeenCalledTimes(2);
    expect(peek).toHaveBeenLastCalledWith(f.ports.current(),cmd({op:"reverse_curve",sources:["loop"]}));
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("does not publish a queued confirmation if Escape retires its lease",async()=>{
    const f=makePorts();
    f.ports.selected=()=>[source];
    let release=()=>{};
    f.peek.mockImplementationOnce(async()=>new Promise(resolve=>{
      release=()=>resolve({lease:f.ports.current()!,bodies:[],curves:[],points:[]});
    }));
    const tool=createExactExtraCurveToolV2(f.ports,()=>undefined);
    expect(tool.start("CrvSeam","0.25","m",chart)).toBe(true);
    await tick();
    const finished=tool.finish();
    f.getSession()?.exactDocumentCancel?.();
    release();
    expect(await finished).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });
  it("acquires a curve after startup, previews a native world-point seam, and Escape discards it",async()=>{
    const f=makePorts();
    const tool=createExactExtraCurveToolV2(f.ports,()=>undefined);
    expect(tool.start("CrvSeam","","m",chart)).toBe(true);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    expect(tool.pickGroup?.([source],"replace")).toBe(true);
    const mode=f.getSession();
    expect(mode?.exactTransformPostSelect).toBeUndefined();
    const point:[number,number,number]=[2,3,7];
    mode?.exactCurveConstruction?.hover?.(point);
    await tick();
    expect(f.peek).toHaveBeenCalledWith(f.ports.current(),cmd({op:"crv_seam_at_point",source:"loop",point:{x:2,y:3,z:7}}));
    mode?.exactCurveConstruction?.point(point);
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    f.getSession()?.exactDocumentCancel?.();
    expect(f.getSession()).toBeNull();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
  });
});

describe("CurveBoolean result confirmation",()=>{
  const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
  function makeBoolean(){
    const f=makePorts();
    const hits=["a-loop","b-loop"].map(id=>({id,kind:"curve" as const,owns:()=>true}));
    const peek=vi.fn(async (_l,c:Record<string,unknown>):Promise<M2Ghost>=>{
      const {mode}=c.op as {mode:string};
      return {lease:f.ports.current()!,bodies:[],points:[],curves:[{
        entityId:"ec-1_1",placement:chart,representation:"nurbs_polyline",
        positions:[[0,0,0],[mode==="intersection"?1:2,0,0],[0,0,0]],
      }]};
    });
    f.ports.peek=peek;
    const owner={},session={};
    const defaults={id:"10000000-0000-4000-8000-000000000001",name:"Default",parent:null,material:null,
      color:[0,0,0,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,visible:true,locked:false,expanded:true};
    const active={...defaults,id:"10000000-0000-4000-8000-000000000002",name:"Results"};
    const objectId="10000000-0000-4000-8000-000000000003";
    const read=():KernelReadProjectionV2=>({
      ...f.ports.current()!,caches:[],unavailable:[],undoDepth:0,redoDepth:0,
      documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],
        layers:[defaults,active],groups:[],definitions:[],materials:[],objects:[],instances:[],definitionViews:[]},
    });
    const creation=captureExactLayerCreationV2(()=>({session,owner,lease:f.ports.current(),view:read(),
      workspaceRevision:0,layerName:active.name,layerVersion:0,selectionVersion:0,defaultWritable:true}),()=>objectId);
    if(creation.kind!=="ready")throw Error(creation.reason);
    const tool=createExactExtraCurveToolV2(f.ports,read);
    const frame=()=>f.paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    return {f,hits,peek,tool,frame,creation,active,objectId};
  }

  it("paints the native intersection before fast Enter publishes it, not the superseded union",async()=>{
    const {f,hits,peek,tool,frame,creation,active,objectId}=makeBoolean();
    f.ports.selected=()=>hits;
    tool.start("CurveBoolean","","m",chart,undefined,creation);
    await tick();
    const union=frame();
    expect(union.curves[0].positions[1][0]).toBe(2);
    expect(tool.text("Mode=Intersection")).toBe(true);
    const done=tool.finish();
    expect(await tool.finish()).toBe(false);
    union.rendered?.();
    await tick();
    expect(f.execute).not.toHaveBeenCalled();
    const current=frame();
    expect(current.curves[0].positions[1][0]).toBe(1);
    const [old,selected]=peek.mock.calls.map(([,c])=>c);
    expect(selected.layer).toBe(active.id);
    expect(old.layer).toBe(active.id);
    expect((selected.object_ids as string[])[0]).toBe(objectId);
    expect(selected.object_ids).toEqual(old.object_ids);
    expect(selected.op).toMatchObject({mode:"intersection",sources:["a-loop","b-loop"]});
    expect(peek).toHaveBeenCalledTimes(2);
    current.rendered?.();
    expect(await done).toBe(true);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),selected);
  });

  it("reuses the actual already-drawn post-selection result on the same Enter",async()=>{
    const {f,hits,peek,tool,frame,creation}=makeBoolean();
    tool.start("CurveBoolean","","m",chart,undefined,creation);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pickGroup?.([hits[0]],"replace");
    tool.pickGroup?.([hits[1]],"replace");
    expect(f.getSession()?.selectedTargetIds).toEqual(["a-loop","b-loop"]);
    tool.pickGroup?.([hits[0]],"remove");
    expect(f.getSession()?.selectedTargetIds).toEqual(["b-loop"]);
    tool.pickGroup?.([hits[0]],"replace");
    expect(f.getSession()?.selectedTargetIds).toEqual(["b-loop","a-loop"]);
    await tick();
    frame().rendered?.();
    const final=peek.mock.lastCall?.[1];
    expect(final?.op).toMatchObject({sources:["b-loop","a-loop"]});
    const staged=peek.mock.calls.length;
    expect(await tool.finish()).toBe(true);
    expect(peek).toHaveBeenCalledTimes(staged);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),final);
  });

  it("allows an offscreen result on the original Enter, but Escape retires the pending write",async()=>{
    const {f,hits,tool,frame,creation}=makeBoolean();
    f.ports.selected=()=>hits;
    tool.start("CurveBoolean","","m",chart,undefined,creation);
    const offscreen=tool.finish();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    frame().frameUnavailable?.();
    expect(await offscreen).toBe(true);
    tool.start("CurveBoolean","Mode=Intersection","m",chart,undefined,creation);
    const cancelled=tool.finish();await tick();
    f.getSession()?.exactDocumentCancel?.();
    expect(await cancelled).toBe(false);
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
});

describe("native staged curve workflow",()=>{
  const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
  const hits=["a","b"].map(id=>({id,kind:"curve" as const,owns:()=>true}));
  const layer="10000000-0000-4000-8000-000000000010",objectId="10000000-0000-4000-8000-000000000011";
  function setupResult(current=()=>true){
    const f=makePorts();
    const peek=vi.fn<M2ToolPorts["peek"]>(async (lease)=>({lease,bodies:[],points:[],curves:[{
      entityId:"result",representation:"nurbs_polyline",placement:chart,positions:[[0,0,0],[1,1,0],[2,1,0]],
    }]}));
    f.ports.peek=peek;
    const creation:NonNullable<Parameters<ReturnType<typeof createExactExtraCurveToolV2>["start"]>[5]> = {
      kind:"ready",authored:true,surfaceOutput:{layer,objectId},current,wrap:command=>({kind:"ready",command}),
    };
    const tool=createExactExtraCurveToolV2(f.ports,()=>undefined);
    const frame=()=>f.paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    return {f,peek,creation,tool,frame};
  }

  it.each([
    ["BlendCrv","BulgeA=1.5",{op:"blend_crv",bulge_a:1.5},true],
    ["Match","Continuity=G0",{op:"match_curve",continuity:0},false],
    ["Connect","DeleteInput=No",{op:"connect_curves",delete_input:false},true],
    ["ArcBlend","Ratio=0.65",{op:"arc_blend",ratio:.65},true],
    ["TweenCurves","Count=4",{op:"tween_curves",count:4},true],
  ] as const)("%s collects ordinary clicks and accepts only the last exact option frame on Enter",async(name,option,fields,creates)=>{
    const {f,peek,creation,tool,frame}=setupResult();
    tool.start(name,"","m",chart,undefined,creation);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pickGroup?.([hits[0]],"replace");
    expect(f.getSession()?.canFinishWithEnter).toBe(false);
    tool.pickGroup?.([hits[1]],"replace");
    expect(f.getSession()?.selectedTargetIds).toEqual(["a","b"]);
    await tick();
    const old=frame();
    expect(tool.text(option)).toBe(true);
    const accepted=tool.finish();
    await tick();
    old.rendered?.();
    expect(f.execute).not.toHaveBeenCalled();
    const latest=peek.mock.lastCall![1];
    expect(latest.op).toMatchObject(fields);
    expect(latest.layer).toBe(creates?layer:undefined);
    if(creates)expect(latest.object_ids).toEqual(expect.arrayContaining([objectId]));
    frame().rendered?.();
    await accepted;
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),latest);
  });

  it("Crv2View keeps plan and elevation selection order through a native final frame",async()=>{
    const {f,peek,creation,tool,frame}=setupResult();
    tool.start("Crv2View","","m",chart,undefined,creation);
    expect(f.getSession()?.prompt).toContain("the plan curve");
    tool.pickGroup?.([hits[0]],"replace");
    expect(f.getSession()?.prompt).toContain("the elevation curve");
    tool.pickGroup?.([hits[1]],"replace");
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command).toMatchObject({layer,object_ids:[objectId],op:{op:"crv2_view",plan:"a",elevation:"b",samples:32}});
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    await accepted;
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it("Reverse accepts normal curve postselection and writes only after the native direction result",async()=>{
    const {f,peek,tool,frame}=setupResult();
    tool.start("Reverse","","m",chart);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pickGroup?.([hits[0]],"replace");
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command.op).toEqual({op:"reverse_curve",sources:["a"]});
    expect(command.layer).toBeUndefined();
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it.each([true,false])("ChangeDegree postselect waits for the final native degree (delete_input=%s)",async delete_input=>{
    const {f,peek,creation,tool,frame}=setupResult();
    tool.start("ChangeDegree",`Degree=3 DeleteInput=${delete_input?"Yes":"No"}`,"m",chart,undefined,creation);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pickGroup?.([hits[0]],"replace");
    await tick();
    const old=frame();
    old.rendered?.();
    expect(tool.text("Degree=4")).toBe(true);
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command.op).toEqual({op:"change_degree",sources:["a"],degree:4,delete_input});
    expect(command.layer).toBe(delete_input?undefined:layer);
    expect(command.object_ids).toEqual(delete_input?undefined:[objectId]);
    old.rendered?.();
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it.each([false,true])("ProjectToCPlane postselects and waits for the native projection (delete_input=%s)",async delete_input=>{
    const {f,peek,creation,tool,frame}=setupResult(()=>!delete_input);
    const raised={...chart,origin:{x:0,y:0,z:1}};
    tool.start("ProjectToCPlane",`DeleteInput=${delete_input?"Yes":"No"}`,"m",raised,undefined,creation);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pickGroup?.([hits[0]],"replace");
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command.op).toEqual({op:"project_to_cplane",sources:["a"],plane:raised,delete_input});
    expect(command.layer).toBe(delete_input?undefined:layer);
    expect(command.object_ids).toEqual(delete_input?undefined:[objectId]);
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it.each([
    [false,0.75,false,4],
    [true,-0.75,true,16],
  ] as const)("OffsetMultiple previews its full native batch before one Enter (two sources=%s)",async(twoSources,distance,bothSides,outputs)=>{
    const {f,peek,creation,tool,frame}=setupResult();
    peek.mockImplementation(async(lease,command)=>({
      lease,bodies:[],points:[],curves:Array.from({length:(command.object_ids as string[]).length},(_,i)=>({
        entityId:`offset_${i+1}`,representation:"line" as const,placement:chart,
        positions:[[0,i+1,0],[4,i+1,0]] as const,
      })),
    }));
    const selected=twoSources?hits:[hits[0]];
    tool.start("OffsetMultiple","","mm",chart,undefined,creation);
    expect(f.getSession()?.options.Count).toBe("3");
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    for(const hit of selected)tool.pickGroup?.([hit],"replace");
    expect(f.getSession()?.selectedTargetIds).toEqual(selected.map(h=>h.id));
    await tick();
    expect(peek.mock.lastCall![1].op).toMatchObject({op:"offset_multiple",count:3});
    const initial=frame();
    expect(tool.text("Count=4")).toBe(true);
    expect(tool.text(`Distance=${distance*1000}mm`)).toBe(true);
    expect(tool.text(`BothSides=${bothSides?"Yes":"No"}`)).toBe(true);
    expect(f.getSession()?.options.Count).toBe("4");
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command.layer).toBe(layer);
    expect(command.op).toEqual({op:"offset_multiple",sources:selected.map(h=>h.id),distance,count:4,samples:32,both_sides:bothSides});
    const ids=command.object_ids as string[];
    expect(ids).toHaveLength(outputs);
    expect(new Set(ids).size).toBe(outputs);
    expect(ids[0]).toBe(objectId);
    expect(frame().curves).toHaveLength(outputs);
    initial.rendered?.();
    expect(f.execute).not.toHaveBeenCalled();
    if(bothSides)frame().frameUnavailable?.();
    else frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  describe.each([
    ["FitCrv",{op:"fit_crv",degree:3}],
    ["SimplifyCrv",{op:"simplify_crv"}],
  ] as const)("%s native refinement", (name,op)=>{
    it.each([false,true])("postselects and confirms the final tolerance once (delete input=%s)",async delete_input=>{
      const {f,peek,creation,tool,frame}=setupResult(()=>!delete_input);
      tool.start(name,"","mm",chart,undefined,creation);
      expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
      tool.pickGroup?.([hits[0]],"replace");
      await tick();
      const previous=frame();
      expect(tool.text("7")).toBe(true);
      expect(tool.text(`DeleteInput=${delete_input?"Yes":"No"}`)).toBe(true);
      expect(f.getSession()?.options.DeleteInput).toBe(delete_input?"Yes":"No");
      const accepted=tool.finish();await tick();
      const command=peek.mock.lastCall![1];
      expect(command.op).toEqual({...op,sources:["a"],tolerance:0.007,delete_input});
      expect(command.layer).toBe(delete_input?undefined:layer);
      expect(command.object_ids).toEqual(delete_input?undefined:[objectId]);
      previous.rendered?.();
      expect(f.execute).not.toHaveBeenCalled();
      if(delete_input)frame().frameUnavailable?.();
      else frame().rendered?.();
      expect(await accepted).toBe(true);
      expect(f.execute).toHaveBeenCalledOnce();
      expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
    });
  });

  it.each([
    [true,true], [true,false], [false,true], [false,false],
  ] as const)("Fair previews the final tolerance and iterations (preselect=%s, in place=%s)",async(preselect,deleteInput)=>{
    const {f,peek,creation,tool,frame}=setupResult(()=>!deleteInput);
    if(preselect)f.ports.selected=()=>[hits[0]];
    tool.start("Fair","Iterations=1","mm",chart,undefined,creation);
    if(!preselect){
      expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
      expect(f.getSession()?.canFinishWithEnter).toBe(false);
      tool.pickGroup?.([hits[0]],"replace");
    }
    expect(f.getSession()?.selectedTargetIds).toEqual(["a"]);
    await tick();
    const old=frame();
    expect(peek.mock.lastCall?.[1].op).toMatchObject({op:"fair_curve",iterations:1});
    expect(tool.text("3")).toBe(true);
    f.getSession()?.exactCurveConstruction?.text("Tolerance=600mm");
    f.getSession()?.exactCurveConstruction?.text(`DeleteInput=${deleteInput?"Yes":"No"}`);
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command.op).toEqual({op:"fair_curve",sources:["a"],iterations:3,tolerance:.6,delete_input:deleteInput});
    expect(command.layer).toBe(deleteInput?undefined:layer);
    expect(command.object_ids).toEqual(deleteInput?undefined:[objectId]);
    old.rendered?.();
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it("Fair Escape retires a pending final native frame without sending a write",async()=>{
    const {f,tool,frame,creation}=setupResult();
    f.ports.selected=()=>[hits[0]];
    tool.start("Fair","","m",chart,undefined,creation);
    await tick();
    const old=frame();
    f.getSession()?.exactCurveConstruction?.text("Tolerance=20mm");
    const accepted=tool.finish();await tick();
    const pending=frame();
    f.getSession()?.exactDocumentCancel?.();
    old?.rendered?.();pending?.rendered?.();
    expect(await accepted).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.getSession()).toBeNull();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
  });

  it("DupBorder accepts a post-selected sheet in the active layer after its exact boundary draws",async()=>{
    const {f,peek,creation,tool,frame}=setupResult();
    const sheet={id:"sheet",kind:"body" as const,owns:()=>true};
    tool.start("DupBorder","","m",chart,undefined,creation);
    expect(f.getSession()?.exactTransformPostSelect?.()).toBe(true);
    tool.pickGroup?.([sheet],"replace");
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command).toMatchObject({layer,op:{op:"dup_border",bodies:["sheet"]}});
    expect(command.object_ids).toEqual(expect.arrayContaining([objectId]));
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it("DupEdge uses the real preselected edge, never its full parent body",async()=>{
    const {f,peek,creation,tool,frame}=setupResult();
    const box={id:"box",kind:"body" as const,owns:()=>true};
    const edge={...box,component:{kind:"edge" as const,id:"edge-top"}};
    f.ports.selected=()=>[box];f.ports.selectedComponents=()=>[edge];
    tool.start("DupEdge","","m",chart,undefined,creation);
    expect(tool.componentPicking?.()).toBe("edge");
    expect(f.getSession()?.exactComponentPostSelect?.()).toBe(true);
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command).toMatchObject({layer,object_ids:[objectId],op:{op:"dup_edge",targets:[{body:"box",edge:"edge-top"}]}});
    expect(command.op).not.toHaveProperty("bodies");
    expect(f.execute).not.toHaveBeenCalled();
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledOnce();
  });

  it("DupEdge retains preselected whole objects until a real edge on that object replaces the fallback",async()=>{
    const {f,peek,creation,tool,frame}=setupResult();
    const box={id:"box",kind:"body" as const,owns:()=>true};
    const edges=["edge-a","edge-b"].map(id=>({...box,component:{kind:"edge" as const,id}}));
    f.ports.selected=()=>[box];
    tool.start("DupEdge","","m",chart,undefined,creation);
    await tick();
    expect(peek.mock.lastCall![1].op).toEqual({op:"dup_edge",bodies:["box"]});
    tool.pickGroup?.(edges,"add");
    tool.pickGroup?.([edges[0]],"remove");
    const accepted=tool.finish();await tick();
    const command=peek.mock.lastCall![1];
    expect(command.op).toEqual({op:"dup_edge",targets:[{body:"box",edge:"edge-b"}]});
    frame().rendered?.();
    expect(await accepted).toBe(true);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),command);
  });

  it.each(["Match","Connect"] as const)("%s does not require a creation layer for a native in-place edit",async name=>{
    const {f,peek,creation,tool,frame}=setupResult(()=>false);
    f.ports.selected=()=>hits;
    tool.start(name,"","m",chart,undefined,creation);
    const accepted=tool.finish();
    await tick();
    const cmd=peek.mock.lastCall![1];
    expect(cmd.op).toMatchObject({delete_input:true});
    expect(cmd.layer).toBeUndefined();
    frame().rendered?.();
    await accepted;
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.ports.current(),cmd);
  });

  it("retains the authored BlendCrv object identity across options and Escape cancels its pending write",async()=>{
    const {f,peek,creation,tool,frame}=setupResult();
    f.ports.selected=()=>hits;
    tool.start("BlendCrv","","m",chart,undefined,creation);
    await tick();const first=peek.mock.lastCall![1];
    expect(tool.text("BulgeA=1.5")).toBe(true);
    const accepted=tool.finish();await tick();
    expect(first.object_ids).toEqual(peek.mock.lastCall![1].object_ids);
    const pending=frame();
    f.getSession()?.exactDocumentCancel?.();
    pending.rendered?.();
    expect(await accepted).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
  });
});
