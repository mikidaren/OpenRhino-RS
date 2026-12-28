import { describe, expect, it, vi } from "vitest";
import { createExactExtraSurfaceToolV2, isExtraSurfaceCommandV2 } from "./exactExtraSurfaceToolV2";
import { m2PreviewPlan } from "./m2PreviewV2";
import { isM2EditV2 } from "./m2NamesV2";
import type { M2Ghost, M2ToolPorts } from "./m2ToolPortsV2";
import type { PreviewFrameV2 } from "./splitResultPreviewV2";
import { createM2WorkbenchV2 } from "./m2WorkbenchV2";
import type { EditHit } from "./orderedExactEditV2";
import type { KernelDisplayPlacementV2, KernelRenderCacheV2 } from "./kernelReadProjectionV2";

const chart: KernelDisplayPlacementV2 = {
  origin: { x: 0, y: 0, z: 0 },
  x_axis: { x: 1, y: 0, z: 0 },
  y_axis: { x: 0, y: 1, z: 0 },
  normal: { x: 0, y: 0, z: 1 },
};

function makePorts(selected: EditHit[] = []) {
  const lease = { documentId: "doc-1", revision: 1 };
  let session: ReturnType<M2ToolPorts["session"]> = null;
  const peek = vi.fn(async (_lease: Parameters<M2ToolPorts["peek"]>[0], _cmd: Parameters<M2ToolPorts["peek"]>[1]):Promise<M2Ghost|undefined> => ({ lease, bodies: [], curves: [], points: [] }));
  const paint = vi.fn();
  const execute = vi.fn(async () => ({ kind: "published" }));
  const report = vi.fn();
  const clear = vi.fn();
  const ports: M2ToolPorts = {
    current: () => lease,
    selected: () => selected,
    clear,
    mint: () => "es-1",
    session: () => session,
    setSession: (s) => { session = s; },
    peek,
    paint,
    execute,
    report,
  };
  return { ports, peek, paint, execute, report, clear, getSession: () => session };
}

const dirBody:KernelRenderCacheV2 = {bodyId:"sheet",placement:chart,positions:[[0,0,0],[1,0,0],[0,1,0]],
  normals:[[0,0,-1],[0,0,-1],[0,0,-1]],indices:[0,2,1],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["source"],edgeSegmentIds:["edge"]};
const dirHit={kind:"body",id:"sheet",owns:()=>true} as EditHit;
const settleDir=async()=>{for(let i=0;i<15;i++)await Promise.resolve();};

describe("exactExtraSurfaceToolV2", () => {
  it("postselects Dir and commits once only after the confirmed native orientation has actually drawn",async()=>{
    const {ports,peek,paint,execute,getSession}=makePorts();
    peek.mockImplementation(async lease=>({lease,bodies:[dirBody],curves:[],points:[]}));
    const tool=createExactExtraSurfaceToolV2(ports,()=>undefined);
    tool.start("Dir","","m",chart);
    expect(getSession()?.exactTransformPostSelect?.()).toBe(true);
    expect(tool.pick(dirHit)).toBe(true);
    const done=tool.finish();await settleDir();
    const frame=paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    expect(frame.bodies[0].indices).toEqual([0,2,1]);
    expect(execute).not.toHaveBeenCalled();
    frame.rendered?.();await done;
    expect(execute).toHaveBeenCalledOnce();
    expect(execute).toHaveBeenCalledWith(expect.anything(),expect.objectContaining({
      type:"extra_surface_op",op:{op:"flip_surface",targets:["sheet"]},
    }));
  });

  it("makes the Dir Flip capsule the same one actual confirmation as Enter",async()=>{
    const {ports,peek,paint,execute,getSession}=makePorts([dirHit]);
    peek.mockImplementation(async lease=>({lease,bodies:[dirBody],curves:[],points:[]}));
    const tool=createExactExtraSurfaceToolV2(ports,()=>undefined);
    tool.start("Dir","","m",chart);
    expect(getSession()?.options.Flip).toBe("Choose");
    // CommandBar delivers this exact key through the live option capture.
    getSession()!.exactCurveConstruction!.text("Flip");
    await settleDir();
    expect(execute).not.toHaveBeenCalled();
    const first=paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    first.rendered?.();await settleDir();
    expect(execute).toHaveBeenCalledOnce();
    expect(tool.active()).toBe(false);
  });

  it("keeps preselected Flip offscreen usable with one confirmation, and Escape retires a pending frame",async()=>{
    const launch=()=>{
      const f=makePorts([dirHit]);
      f.peek.mockImplementation(async lease=>({lease,bodies:[dirBody],curves:[],points:[]}));
      const tool=createExactExtraSurfaceToolV2(f.ports,()=>undefined);
      tool.start("Flip","","m",chart);
      return {...f,tool};
    };
    const f=launch();await settleDir();
    const before=f.paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    before.frameUnavailable?.();
    const go=f.tool.finish();await settleDir();
    const confirmed=f.paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    expect(confirmed).not.toBe(before);
    expect(f.execute).not.toHaveBeenCalled();
    confirmed.frameUnavailable?.();await go;
    expect(f.execute).toHaveBeenCalledOnce();
    const g=launch();const stop=g.tool.finish();await settleDir();
    const waiting=g.paint.mock.lastCall?.[0] as M2Ghost&PreviewFrameV2;
    g.getSession()?.exactDocumentCancel?.();waiting.rendered?.();await stop;
    expect(g.execute).not.toHaveBeenCalled();
  });

  it("registers all 14 Wave 4B commands", () => {
    const all = [
      "NetworkSrf", "Patch", "BlendSrf", "FilletSrf", "Flip", "Dir", "UnrollSrf",
      "CutPlane", "PlaneThroughPt", "SrfPtGrid",
      "ExtrudeCrvTapered", "ExtrudeCrvToPoint", "ExtrudeCrvAlongCrv", "CreateSolid",
    ];
    for (const name of all) {
      expect(isExtraSurfaceCommandV2(name)).toBe(true);
      expect(isM2EditV2(name, "")).toBe(true);
    }
  });

  it("recognizes extra_surface_op in m2PreviewPlan", () => {
    const plan = m2PreviewPlan({
      type: "extra_surface_op",
      output_prefix: "es-1",
      op: { op: "cut_plane", origin: { x: 0, y: 0, z: 0 }, normal: { x: 0, y: 0, z: 1 }, size: 4 },
    });
    expect(plan).toBeDefined();
    expect(plan?.kind).toBe("body");
    expect(plan?.owner).toBe("es-1");
    expect(plan?.outputs(["es-1_1"], [])).toBe(true);
  });

  it("drives CutPlane live preview -> bare numeric size -> commit", async () => {
    const { ports, peek, paint, execute, clear, getSession } = makePorts();
    const tool = createExactExtraSurfaceToolV2(ports, () => undefined);
    expect(tool.start("CutPlane", "", "m", chart)).toBe(true);
    expect(getSession()?.canFinishWithEnter).toBe(true);

    expect(tool.text("6")).toBe(true);
    expect(getSession()?.options.Size).toContain("6");

    await new Promise((r) => setTimeout(r, 0));
    expect(peek).toHaveBeenCalled();

    await tool.finish();
    expect(execute).toHaveBeenCalledTimes(1);
    expect(clear).toHaveBeenCalledTimes(1);
    expect(paint).toHaveBeenLastCalledWith(undefined);
    expect(tool.active()).toBe(false);
  });

  it("supports Dir flip_surface and ExtrudeCrvTapered bare numeric distance", async () => {
    const { ports, execute, getSession } = makePorts();
    const tool = createExactExtraSurfaceToolV2(ports, () => undefined);
    tool.start("Dir", "", "m", chart);
    tool.pick({ kind: "body", id: "srf1", owns: () => true } as never);
    expect(getSession()?.options.Flip).toBe("Choose");
    expect(tool.text("flip")).toBe(true);
    await settleDir();
    expect(execute).toHaveBeenCalledWith(
      expect.anything(),
      expect.objectContaining({
        type: "extra_surface_op",
        op: { op: "flip_surface", targets: ["srf1"] },
      }),
    );

    tool.start("ExtrudeCrvTapered", "", "m", chart);
    expect(tool.text("5")).toBe(true);
    expect(getSession()?.options.Distance).toContain("5");
    tool.cancel(false);
  });
});

const hit = (id: string, kind: EditHit["kind"] = "body", component?: {kind:"edge"|"face";id:string}): EditHit => ({id, kind, owns:()=>true, component});
const tick=()=>new Promise<void>(resolve=>setTimeout(resolve,0));

describe("Wave 5 native surface commands",()=>{
  it("postpicks authenticated MatchSrf edges and restages G2 Average without writing before Enter",async()=>{
    const h=makePorts(),t=createExactExtraSurfaceToolV2(h.ports,()=>undefined);
    expect(t.start("MatchSrf","","m",chart)).toBe(true);
    expect(t.componentPicking?.()).toBe("edge");
    expect(t.pick(hit("a","body",{kind:"edge",id:"a1"}))).toBe(true);
    expect(h.getSession()?.canFinishWithEnter).toBe(false);
    expect(t.pick(hit("b","body",{kind:"edge",id:"b1"}))).toBe(true);
    expect(t.text("Continuity=G2")).toBe(true);
    expect(t.text("Average")).toBe(true);
    await tick();
    expect(h.peek).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({op:{
      op:"match_srf",a:"a",b:"b",edge_a:"a1",edge_b:"b1",continuity:2,average:true,
    }}),expect.any(Function));
    const plan=m2PreviewPlan(h.peek.mock.lastCall![1])!;
    expect(plan.outputs(["b","a"],[])).toBe(true);
    expect(plan.outputs(["a"],[])).toBe(false);
    expect(h.execute).not.toHaveBeenCalled();
    await t.finish();
    expect(h.execute).toHaveBeenCalledTimes(1);
    expect(h.getSession()).toBeNull();
  });

  it("preselects surfaces, offers a smooth merge, and correlates both output and removed native bodies",async()=>{
    const h=makePorts([hit("a"),hit("b")]),t=createExactExtraSurfaceToolV2(h.ports,()=>undefined);
    expect(t.start("MergeSrf","Smooth=Yes","m",chart)).toBe(true);
    await tick();
    const cmd=h.peek.mock.lastCall![1];
    expect(cmd).toMatchObject({op:{op:"merge_srf",a:"a",b:"b",smooth:true}});
    const plan=m2PreviewPlan(cmd)!;
    expect(plan.outputs(["es-1_1"],["a","b"])).toBe(true);
    expect(plan.outputs(["es-1_1"],["a"])).toBe(false);
    expect(plan.outputs(["other"],["a","b"])).toBe(false);
    t.cancel();
    expect(h.paint).toHaveBeenLastCalledWith(undefined);
    expect(h.execute).not.toHaveBeenCalled();
  });

  it("routes Rebuild and ChangeDegree by a preselected surface or the actual postselected entity",async()=>{
    const h=makePorts(),w=createM2WorkbenchV2(h.ports,()=>undefined,vi.fn());
    expect(w.start("Rebuild","","m",chart)).toBe(true);
    expect(w.pick(hit("panel"))).toBe(true);
    expect(w.text("UCount")).toBe(true);
    expect(w.text("9")).toBe(true);
    expect(w.text("VDegree=2")).toBe(true);
    await tick();
    expect(h.peek).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({op:expect.objectContaining({
      op:"rebuild_surface",targets:["panel"],u_count:9,degree_v:2,
    })}),expect.any(Function));
    await w.finish();
    const p=makePorts([hit("roof")]),d=createM2WorkbenchV2(p.ports,()=>undefined,vi.fn());
    const curveCopyLayer={kind:"ready" as const,authored:true,surfaceOutput:{layer:"active-layer",objectId:"copy-id"},
      current:()=>false,wrap:(command:Parameters<M2ToolPorts["execute"]>[1])=>({kind:"ready" as const,command})};
    expect(d.start("ChangeDegree","UDegree=4 VDegree=5","m",chart,undefined,curveCopyLayer)).toBe(true);
    await tick();
    const wire={type:"extra_surface_op",output_prefix:"es-1",op:{
      op:"change_surface_degree",targets:["roof"],degree_u:4,degree_v:5,
    }};
    expect(p.peek).toHaveBeenLastCalledWith(expect.anything(),wire,expect.any(Function));
    await d.finish();
    expect(p.execute).toHaveBeenCalledWith(expect.anything(),wire);
  });

  it("preserves curve Rebuild in the shared no-preselection path",async()=>{
    const h=makePorts(),w=createM2WorkbenchV2(h.ports,()=>undefined,vi.fn());
    expect(w.start("Rebuild","PointCount=7 Degree=3","m",chart)).toBe(true);
    expect(w.pick(hit("rail","curve"))).toBe(true);
    await w.finish(); // retain the curve tool's existing selection confirmation
    await tick();
    expect(h.peek).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({
      type:"curve_edit",edits:[expect.objectContaining({operation:"rebuild_curves",sources:["rail"],count:7,degree:3})],
    }));
  });

  it("generates native Heightfield on two corners in the active chart and captured layer",async()=>{
    const h=makePorts(),t=createExactExtraSurfaceToolV2(h.ports,()=>undefined);
    const rotated={...chart,x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0}};
    const creation={kind:"ready" as const,authored:true,current:()=>true,wrap:vi.fn(),
      surfaceOutput:{layer:"terrain",objectId:"native-root"}};
    expect(t.start("Heightfield","Height=1200mm UCount=5 VCount=7","mm",rotated,undefined,creation)).toBe(true);
    expect(h.getSession()?.canFinishWithEnter).toBe(false);
    h.getSession()!.exactCurveConstruction!.point([2,3,1]);
    h.getSession()!.exactCurveConstruction!.hover?.([-4,8,1]);
    await tick();
    expect(h.peek).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({layer:"terrain",object_ids:["native-root"],op:{
      op:"heightfield",plane:{...rotated,origin:{x:2,y:3,z:1}},width:5,depth:6,u_count:5,v_count:7,height:1.2,heights:[],
    }}),expect.any(Function));
    expect(h.getSession()?.canFinishWithEnter).toBe(false);
    h.getSession()!.exactCurveConstruction!.point([-4,8,1]);
    await t.finish();
    expect(h.execute).toHaveBeenCalledTimes(1);
  });

  it("moves a native face to a second face, or to an explicitly picked point",async()=>{
    const h=makePorts([hit("body","body",{kind:"face",id:"front"})]),t=createExactExtraSurfaceToolV2(h.ports,()=>undefined);
    expect(t.start("MoveFace","_ToBoundary","mm",chart)).toBe(true);
    expect(t.componentPicking?.()).toBe("face");
    expect(t.pick(hit("cutter","body",{kind:"face",id:"f0"}))).toBe(true);
    await tick();
    expect(h.peek).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({op:{
      op:"move_face_to_boundary",target:{body:"body",face:"front"},boundary:{body:"cutter",face:"f0"},
    }}),expect.any(Function));
    expect(t.text("Point")).toBe(true);
    h.getSession()!.exactCurveConstruction!.point([0.5,0.8,1.2]);
    await t.finish();
    expect(h.execute).toHaveBeenCalledWith(expect.anything(),expect.objectContaining({op:{
      op:"move_face_to_boundary",target:{body:"body",face:"front"},point:{x:0.5,y:0.8,z:1.2},
    }}));
  });
});
