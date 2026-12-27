import { describe, expect, it, vi } from "vitest";
import { createExactPipeCommandToolV2 } from "./exactPipeCommandToolV2";

const lease = { documentId: "doc-1", revision: 1 };
const curve = { kind: "curve" as const, entityId: "c1", documentId: "doc-1", revision: 1 };

describe("exactPipeCommandToolV2", () => {
  it("runs immediately when curve is pre-selected and radius is supplied", async () => {
    const execute = vi.fn(async () => ({ kind: "published" }));
    const tool = createExactPipeCommandToolV2({
      current: () => lease,
      selectedCurve: () => curve,
      ownsCurve: () => true,
      wrapLayer: (cmd) => cmd,
      execute,
      mintId: () => "pipe-1",
      report: () => {},
    });
    expect(tool.start("Pipe", "200mm _Cap=Round", "m")).toBe(true);
    await new Promise((r) => setTimeout(r, 0));
    expect(execute).toHaveBeenCalledWith(lease, {
      type: "pipe_entity",
      id: "pipe-1",
      rail: "c1",
      radius_start: 0.2,
      radius_end: 0.2,
      cap: "round",
    });
  });

  it("supports post-selecting a curve and pressing Enter for default radius", async () => {
    const execute = vi.fn(async () => ({ kind: "published" }));
    const tool = createExactPipeCommandToolV2({
      current: () => lease,
      selectedCurve: () => undefined,
      ownsCurve: () => true,
      wrapLayer: (cmd) => cmd,
      execute,
      mintId: () => "pipe-2",
      report: () => {},
    });
    tool.start("Pipe", "", "m");
    expect(tool.pickCurve(curve)).toBe(true);
    expect(tool.finish()).toBe(true);
    await new Promise((r) => setTimeout(r, 0));
    expect(execute).toHaveBeenCalledWith(lease, {
      type: "pipe_entity",
      id: "pipe-2",
      rail: "c1",
      radius_start: 0.1,
      radius_end: 0.1,
      cap: "flat",
    });
  });
});
