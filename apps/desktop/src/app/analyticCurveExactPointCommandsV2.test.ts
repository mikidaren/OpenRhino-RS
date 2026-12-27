import { describe, expect, it } from "vitest";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { ExactPointContextV2, ExactPointDraftV2, ExactPointStepV2 } from "./exactPointCommandV2";
import { analyticCurveExactPointCommandsV2 } from "./analyticCurveExactPointCommandsV2";
import type { Pt } from "./types";

type NurbsCommand = {
  type: "nurbs_curve";
  id: string;
  degree: number;
  knots: number[];
  controls: [number, number, number, number][];
  closed: boolean;
};

const ctx: ExactPointContextV2 = {
  id: "crv-1",
  plane: WORLD_TOP_CPLANE,
  units: "m",
};

function asDraft(step: ExactPointStepV2): ExactPointDraftV2 {
  expect("step" in step).toBe(true);
  return step as ExactPointDraftV2;
}

function asNurbs(step: ExactPointStepV2): NurbsCommand {
  expect("command" in step).toBe(true);
  const cmd = (step as { command: Record<string, unknown> }).command as unknown as NurbsCommand;
  assertRustNurbsInvariants(cmd);
  return cmd;
}

/** Strict verification of Rust KernelCommandV2::NurbsCurve wire contract invariants. */
function assertRustNurbsInvariants(cmd: NurbsCommand) {
  expect(Object.keys(cmd).sort()).toEqual(["closed", "controls", "degree", "id", "knots", "type"]);
  expect(cmd.type).toBe("nurbs_curve");
  expect(typeof cmd.id).toBe("string");
  expect(typeof cmd.closed).toBe("boolean");
  expect(Number.isInteger(cmd.degree)).toBe(true);
  expect(cmd.degree).toBeGreaterThanOrEqual(1);
  expect(cmd.controls.length).toBeGreaterThanOrEqual(cmd.degree + 1);
  for (const c of cmd.controls) {
    expect(c).toHaveLength(4);
    expect(c.every(Number.isFinite)).toBe(true);
    expect(c[3]).toBeGreaterThan(0);
  }
  const n = cmd.controls.length;
  const p = cmd.degree;
  expect(cmd.knots).toHaveLength(n + p + 1);
  expect(cmd.knots.every(Number.isFinite)).toBe(true);
  // Non-decreasing
  for (let i = 1; i < cmd.knots.length; i++) {
    expect(cmd.knots[i]!).toBeGreaterThanOrEqual(cmd.knots[i - 1]!);
  }
  // Clamped start and end
  for (let i = 0; i <= p; i++) {
    expect(cmd.knots[i]).toBe(cmd.knots[0]);
    expect(cmd.knots[n + i]).toBe(cmd.knots[n]);
  }
  // Non-empty parameter domain
  expect(cmd.knots[p]!).toBeLessThan(cmd.knots[n]!);
  // No interior knot multiplicity >= degree + 1
  const tMin = cmd.knots[p]!;
  const tMax = cmd.knots[n]!;
  let i = p + 1;
  while (i < n) {
    const val = cmd.knots[i]!;
    let count = 0;
    while (i < n && cmd.knots[i] === val) {
      count++;
      i++;
    }
    if (val > tMin && val < tMax) {
      expect(count).toBeLessThanOrEqual(p);
    }
  }
}

/** Independent rational de Boor evaluator for Euclidean [x, y, z, w] controls. */
function evalNurbs(cmd: NurbsCommand, t: number): Pt {
  const p = cmd.degree;
  const n = cmd.controls.length - 1;
  const knots = cmd.knots;
  const tMin = knots[p]!;
  const tMax = knots[n + 1]!;
  const u = Math.max(tMin, Math.min(tMax, t));

  let span = p;
  if (u >= tMax) {
    span = n;
  } else {
    while (span < n && u >= knots[span + 1]!) span++;
  }

  const d: [number, number, number, number][] = [];
  for (let j = 0; j <= p; j++) {
    const c = cmd.controls[span - p + j]!;
    const w = c[3];
    d.push([c[0] * w, c[1] * w, c[2] * w, w]);
  }
  for (let r = 1; r <= p; r++) {
    for (let j = p; j >= r; j--) {
      const kLeft = knots[span - p + j]!;
      const kRight = knots[span + 1 + j - r]!;
      const denom = kRight - kLeft;
      const alpha = denom > 0 ? (u - kLeft) / denom : 0;
      const prev = d[j - 1]!;
      const curr = d[j]!;
      d[j] = [
        (1 - alpha) * prev[0] + alpha * curr[0],
        (1 - alpha) * prev[1] + alpha * curr[1],
        (1 - alpha) * prev[2] + alpha * curr[2],
        (1 - alpha) * prev[3] + alpha * curr[3],
      ];
    }
  }
  const h = d[p]!;
  return [h[0] / h[3], h[1] / h[3], h[2] / h[3]];
}

function dist(a: Pt, b: Pt): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

describe("analyticCurveExactPointCommandsV2", () => {
  it("Parabola default mode (vertex -> axis -> end) produces exact quadratic Bezier", () => {
    const def = analyticCurveExactPointCommandsV2.Parabola!;
    let d = def.start("", ctx)!;
    d = asDraft(d.step({ kind: "point", point: [0, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [10, 0, 0] }));
    const preview = d.preview!([4, 8, 0]);
    expect(preview?.curves.length).toBe(1);
    const cmd = asNurbs(d.step({ kind: "point", point: [4, 8, 0] }));

    expect(cmd.degree).toBe(2);
    expect(cmd.knots).toEqual([0, 0, 0, 1, 1, 1]);
    expect(cmd.controls.every(c => c[3] === 1)).toBe(true);
    // Midpoint is vertex (0,0,0)
    expect(dist(evalNurbs(cmd, 0.5), [0, 0, 0])).toBeLessThan(1e-6);
    // Endpoints match (4, ±8, 0)
    expect(dist(evalNurbs(cmd, 0), [4, -8, 0])).toBeLessThan(1e-6);
    expect(dist(evalNurbs(cmd, 1), [4, 8, 0])).toBeLessThan(1e-6);
    // Every point satisfies x = (4/64) * y^2 = y^2 / 16
    for (let i = 0; i <= 20; i++) {
      const p = evalNurbs(cmd, i / 20);
      expect(Math.abs(p[0] - (p[1] * p[1]) / 16)).toBeLessThan(1e-6);
    }
  });

  it("Parabola _Focus mode (focus -> vertex -> end) satisfies focus-directrix identity", () => {
    const def = analyticCurveExactPointCommandsV2.Parabola!;
    let d = def.start("_Focus", ctx)!;
    const focus: Pt = [2, 0, 0];
    const vertex: Pt = [0, 0, 0];
    d = asDraft(d.step({ kind: "point", point: focus }));
    d = asDraft(d.step({ kind: "point", point: vertex }));
    const cmd = asNurbs(d.step({ kind: "point", point: [8, 8, 0] }));

    expect(cmd.degree).toBe(2);
    expect(cmd.knots).toEqual([0, 0, 0, 1, 1, 1]);
    expect(dist(evalNurbs(cmd, 0.5), vertex)).toBeLessThan(1e-6);
    // f = 2 => directrix is x = -2. Check |P - focus| == x + f everywhere.
    for (let i = 0; i <= 20; i++) {
      const p = evalNurbs(cmd, i / 20);
      expect(Math.abs(dist(p, focus) - (p[0] + 2))).toBeLessThan(1e-6);
    }
  });

  it("Hyperbola (center -> focus -> vertex -> end) is an exact rational quadratic hyperbola", () => {
    const def = analyticCurveExactPointCommandsV2.Hyperbola!;
    // c = 5, a = 3 => b = 4
    let d = def.start("", ctx)!;
    d = asDraft(d.step({ kind: "point", point: [0, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [5, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [3, 0, 0] }));
    const cmd = asNurbs(d.step({ kind: "point", point: [5, 4 * Math.sinh(1), 0] }));

    expect(cmd.degree).toBe(2);
    expect(cmd.knots).toEqual([0, 0, 0, 1, 1, 1]);
    expect(cmd.controls[1]![3]).toBeGreaterThan(1);
    expect(cmd.controls[1]![3]).toBeCloseTo(Math.cosh(1), 6);
    // Midpoint at t = 0.5 must equal vertex (3, 0, 0)
    expect(dist(evalNurbs(cmd, 0.5), [3, 0, 0])).toBeLessThan(1e-6);
    // Every point satisfies x^2 / a^2 - y^2 / b^2 = 1
    for (let i = 0; i <= 20; i++) {
      const p = evalNurbs(cmd, i / 20);
      const lhs = (p[0] * p[0]) / 9 - (p[1] * p[1]) / 16;
      expect(Math.abs(lhs - 1)).toBeLessThan(1e-6);
    }
  });

  it("Hyperbola supports typed eccentricity", () => {
    const def = analyticCurveExactPointCommandsV2.Hyperbola!;
    let d = def.start("", ctx)!;
    d = asDraft(d.step({ kind: "point", point: [0, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [10, 0, 0] }));
    d = asDraft(d.step({ kind: "text", text: "e=2" })); // a = 5
    const cmd = asNurbs(d.step({ kind: "text", text: "span=10" }));
    expect(dist(evalNurbs(cmd, 0.5), [5, 0, 0])).toBeLessThan(1e-6);
  });

  it("Catenary emits 13-control degree-3 clamped NURBS matching analytic cosh", () => {
    const def = analyticCurveExactPointCommandsV2.Catenary!;
    let d = def.start("", ctx)!;
    d = asDraft(d.step({ kind: "point", point: [0, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [100, 0, 0] }));
    const preview = d.preview!([50, 0, -25]);
    expect(preview?.curves.length).toBe(1);
    const cmd = asNurbs(d.step({ kind: "text", text: "sag=25" }));

    expect(cmd.degree).toBe(3);
    expect(cmd.controls).toHaveLength(13);
    expect(cmd.knots).toHaveLength(17);
    expect(dist(evalNurbs(cmd, 0), [0, 0, 0])).toBeLessThan(1e-4);
    expect(dist(evalNurbs(cmd, 1), [100, 0, 0])).toBeLessThan(1e-4);
    expect(dist(evalNurbs(cmd, 0.5), [50, 0, -25])).toBeLessThan(1e-4);

    // Also test length= mode
    let d2 = def.start("", ctx)!;
    d2 = asDraft(d2.step({ kind: "point", point: [0, 0, 0] }));
    d2 = asDraft(d2.step({ kind: "point", point: [100, 0, 0] }));
    const cmdLen = asNurbs(d2.step({ kind: "text", text: "length=120" }));
    expect(cmdLen.controls).toHaveLength(13);
    expect(cmdLen.knots).toHaveLength(17);
    // Midpoint sags below z = 0
    expect(evalNurbs(cmdLen, 0.5)[2]).toBeLessThan(-10);
  });

  it("Conic default and _Tangent modes emit exact rational quadratic with clamped rho", () => {
    const def = analyticCurveExactPointCommandsV2.Conic!;
    // Default mode: start -> end -> apex -> rho
    let d = def.start("", ctx)!;
    d = asDraft(d.step({ kind: "point", point: [0, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [10, 0, 0] }));
    d = asDraft(d.step({ kind: "point", point: [5, 10, 0] }));
    const cmdPara = asNurbs(d.step({ kind: "text", text: "rho=0.5" }));
    expect(cmdPara.degree).toBe(2);
    expect(cmdPara.controls[1]![3]).toBeCloseTo(1, 6);
    expect(dist(evalNurbs(cmdPara, 0.5), [5, 5, 0])).toBeLessThan(1e-6);

    // Extreme rho is clamped smoothly to [0.01, 0.99]
    const cmdClamped = asNurbs(d.step({ kind: "text", text: "rho=1.5" }));
    expect(cmdClamped.controls[1]![3]).toBeCloseTo(0.99 / 0.01, 4);

    // _Tangent mode
    let dt = def.start("_Tangent", ctx)!;
    dt = asDraft(dt.step({ kind: "point", point: [0, 0, 0] }));
    dt = asDraft(dt.step({ kind: "point", point: [1, 2, 0] })); // intersects at (5, 10, 0)
    dt = asDraft(dt.step({ kind: "point", point: [10, 0, 0] }));
    dt = asDraft(dt.step({ kind: "point", point: [9, 2, 0] }));
    const cmdTan = asNurbs(dt.step({ kind: "text", text: "rho=0.5" }));
    expect(dist(cmdTan.controls[1]!.slice(0, 3) as Pt, [5, 10, 0])).toBeLessThan(1e-6);
    expect(dist(evalNurbs(cmdTan, 0.5), [5, 5, 0])).toBeLessThan(1e-6);
  });

  it("HandleCurve builds piecewise cubic Bezier with interior knot multiplicity 3", () => {
    const def = analyticCurveExactPointCommandsV2.HandleCurve!;
    let d = def.start("", ctx)!;
    expect(d.canFinish).toBe(false);
    d = asDraft(d.step({ kind: "point", point: [0, 0, 0] })); // A0
    d = asDraft(d.step({ kind: "point", point: [10, 20, 0] })); // H0
    d = asDraft(d.step({ kind: "point", point: [30, 0, 0] })); // A1
    expect(d.canFinish).toBe(true);
    d = asDraft(d.step({ kind: "point", point: [40, 10, 0] })); // H1
    d = asDraft(d.step({ kind: "point", point: [60, 0, 0] })); // A2
    const cmd = asNurbs(d.step({ kind: "finish" }));

    expect(cmd.degree).toBe(3);
    expect(cmd.controls).toHaveLength(7); // 3 * 2 + 1
    expect(cmd.knots).toEqual([0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 2]);
    // Passes through every anchor exactly
    expect(dist(evalNurbs(cmd, 0), [0, 0, 0])).toBeLessThan(1e-6);
    expect(dist(evalNurbs(cmd, 1), [30, 0, 0])).toBeLessThan(1e-6);
    expect(dist(evalNurbs(cmd, 2), [60, 0, 0])).toBeLessThan(1e-6);
  });

  it("CurveThroughPt interpolates 2, 3, and 5 3D points exactly", () => {
    const def = analyticCurveExactPointCommandsV2.CurveThroughPt!;

    // 2 points => degree 1
    let d2 = def.start("", ctx)!;
    d2 = asDraft(d2.step({ kind: "point", point: [0, 0, 0] }));
    d2 = asDraft(d2.step({ kind: "point", point: [10, 5, 3] }));
    const c2 = asNurbs(d2.step({ kind: "finish" }));
    expect(c2.degree).toBe(1);
    expect(dist(evalNurbs(c2, 0), [0, 0, 0])).toBeLessThan(1e-6);
    expect(dist(evalNurbs(c2, 1), [10, 5, 3])).toBeLessThan(1e-6);

    // 3 points => degree 2
    const pts3: Pt[] = [
      [0, 0, 0],
      [5, 8, 2],
      [12, 0, 4],
    ];
    let d3 = def.start("", ctx)!;
    for (const p of pts3) d3 = asDraft(d3.step({ kind: "point", point: p }));
    const c3 = asNurbs(d3.step({ kind: "finish" }));
    expect(c3.degree).toBe(2);
    const l1 = dist(pts3[0]!, pts3[1]!);
    const l2 = dist(pts3[1]!, pts3[2]!);
    expect(dist(evalNurbs(c3, l1 / (l1 + l2)), pts3[1]!)).toBeLessThan(1e-6);

    // 5 3D points => degree 3 cubic B-spline interpolation
    const pts5: Pt[] = [
      [0, 0, 0],
      [10, 15, 5],
      [25, -5, 12],
      [40, 20, 3],
      [60, 0, -4],
    ];
    let d5 = def.start("", ctx)!;
    expect(d5.planePolicy).toBe("free");
    for (const p of pts5) d5 = asDraft(d5.step({ kind: "point", point: p }));
    const c5 = asNurbs(d5.step({ kind: "finish" }));
    expect(c5.degree).toBe(3);

    // Compute chord-length parameters and assert exact interpolation at every point
    const uBar: number[] = [0];
    let total = 0;
    for (let i = 1; i < pts5.length; i++) {
      total += dist(pts5[i - 1]!, pts5[i]!);
      uBar.push(total);
    }
    for (let i = 0; i < pts5.length; i++) {
      const u = uBar[i]! / total;
      expect(dist(evalNurbs(c5, u), pts5[i]!)).toBeLessThan(1e-6);
    }
  });
});
