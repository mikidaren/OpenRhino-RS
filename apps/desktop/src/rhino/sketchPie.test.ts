import { describe, expect, it } from "vitest";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "../viewport/cplane";
import { findCommandSpec } from "./commands";
import {
  applyInteractivePoint,
  applyInteractiveTextInput,
  computeInteractivePreview,
  startInteractiveSession,
} from "./interactive";

const L = "Default";

describe("SketchUp Pie sector tool", () => {
  it("registers Pie command and creates closed CCW/CW sectors matching live preview", () => {
    expect(findCommandSpec("Pie")?.name).toBe("Pie");

    const s0 = startInteractiveSession("Pie", {}, [], undefined, undefined, WORLD_TOP_CPLANE);
    expect(s0.prompt).toBe("Center of pie:");
    const s1 = applyInteractivePoint(s0, [0, 0, 0], L, []).session!;
    expect(s1.prompt).toBe("Pie start point:");
    const s2 = applyInteractivePoint(s1, [2, 0, 0], L, []).session!;
    expect(s2.prompt).toBe("Pie end direction:");

    const preview = computeInteractivePreview(s2, [0, 3, 0], [], []);
    expect(preview.curves).toHaveLength(1);
    const out = applyInteractivePoint(s2, [0, 3, 0], L, []);
    expect(out.status).toBe("commit");
    const curve = out.newCurves![0]!;
    expect(curve.closed).toBe(true);
    expect(curve.kind).toBe("Polyline");
    expect(preview.curves[0]!.points).toEqual(curve.points);
    expect(curve.points[0]).toEqual({ x: 0, y: 0, z: 0 });
    expect(curve.points[1]!.x).toBeCloseTo(2, 6);
    expect(curve.points[1]!.y).toBeCloseTo(0, 6);
    // All arc points remain at radius 2 from center
    for (const p of curve.points.slice(1)) {
      expect(Math.hypot(p.x, p.y, p.z)).toBeCloseTo(2, 6);
    }

    // CW toggle sweeps 270 degrees (more points than CCW 90 degrees)
    const cw = applyInteractiveTextInput(s2, "Direction=CW", [0, 3, 0], L, []).session!;
    expect(cw.options.Direction).toBe("CW");
    const cwOut = applyInteractivePoint(cw, [0, 3, 0], L, []);
    expect(cwOut.status).toBe("commit");
    expect(cwOut.newCurves![0]!.points.length).toBeGreaterThan(curve.points.length);
  });

  it("works on a tilted construction plane", () => {
    const s0 = startInteractiveSession("Pie", {}, [], undefined, undefined, WORLD_FRONT_CPLANE);
    const s1 = applyInteractivePoint(s0, [1, 0, 1], L, []).session!;
    const s2 = applyInteractivePoint(s1, [3, 0, 1], L, []).session!;
    const out = applyInteractivePoint(s2, [1, 0, 3], L, []);
    expect(out.status).toBe("commit");
    const pts = out.newCurves![0]!.points;
    expect(pts[0]).toEqual({ x: 1, y: 0, z: 1 });
    for (const p of pts) expect(p.y).toBeCloseTo(0, 6);
  });
});
