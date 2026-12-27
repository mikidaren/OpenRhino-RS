import { describe, expect, it, vi } from "vitest";
import { createExactExtraSurfaceToolV2, isExtraSurfaceCommandV2 } from "./exactExtraSurfaceToolV2";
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

describe("exactExtraSurfaceToolV2", () => {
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
    expect(getSession()?.options.Flip).toBe("Normal");
    expect(tool.text("flip")).toBe(true);
    expect(getSession()?.options.Flip).toBe("Reversed");
    await tool.finish();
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
