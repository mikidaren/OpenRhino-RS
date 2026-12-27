import { describe, expect, it, vi } from "vitest";
import { createExactExtraCurveToolV2, isExtraCurveCommandV2 } from "./exactExtraCurveToolV2";
import { m2PreviewPlan } from "./m2PreviewV2";
import { isM2EditV2 } from "./m2NamesV2";
import type { M2ToolPorts } from "./m2ToolPortsV2";
import type { KernelDisplayPlacementV2 } from "./kernelReadProjectionV2";

const chart: KernelDisplayPlacementV2 = {
  origin: [0, 0, 0],
  xAxis: [1, 0, 0],
  yAxis: [0, 1, 0],
  zAxis: [0, 0, 1],
  normal: [0, 0, 1],
} as KernelDisplayPlacementV2;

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
