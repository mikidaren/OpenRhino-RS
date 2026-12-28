import { describe, expect, it, vi } from "vitest";
import { createExactExtraCurveToolV2, isExtraCurveCommandV2 } from "./exactExtraCurveToolV2";
import { m2PreviewPlan } from "./m2PreviewV2";
import { isM2EditV2 } from "./m2NamesV2";
import type { M2ToolPorts } from "./m2ToolPortsV2";
import type { KernelDisplayPlacementV2 } from "./kernelReadProjectionV2";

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
