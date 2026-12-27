import { describe, expect, it } from "vitest";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { ExactPointDraftV2, ExactPointInputV2 } from "./exactPointCommandV2";
import { lineVariantExactPointCommandsV2 as commands } from "./lineVariantsExactPointCommandsV2";

const context = { id: "line-id", plane: WORLD_TOP_CPLANE, units: "m" } as const;

const advance = (draft: ExactPointDraftV2, input: ExactPointInputV2): ExactPointDraftV2 => {
  const next = draft.step(input);
  if (!("step" in next)) throw Error(`Expected draft, got: ${JSON.stringify(next)}`);
  return next;
};

const expectLineClose = (
  actual: unknown,
  id: string,
  start: [number, number, number],
  end: [number, number, number],
  digits = 6,
) => {
  expect(actual).toHaveProperty("command.type", "line");
  expect(actual).toHaveProperty("command.id", id);
  const cmd = (actual as { command: { start: { x: number; y: number; z: number }; end: { x: number; y: number; z: number } } }).command;
  expect(cmd.start.x).toBeCloseTo(start[0], digits);
  expect(cmd.start.y).toBeCloseTo(start[1], digits);
  expect(cmd.start.z).toBeCloseTo(start[2], digits);
  expect(cmd.end.x).toBeCloseTo(end[0], digits);
  expect(cmd.end.y).toBeCloseTo(end[1], digits);
  expect(cmd.end.z).toBeCloseTo(end[2], digits);
};

describe("lineVariantExactPointCommandsV2", () => {
  it("LineBothSides creates symmetric lines from clicks, typed half-lengths, and previews full length", () => {
    const start = commands.LineBothSides.start("", context)!;
    const mid = advance(start, { kind: "point", point: [2, 3, 0] });
    const preview = mid.preview?.([5, 3, 0]);
    expect(preview?.guideLines).toEqual([{ from: [-1, 3, 0], to: [5, 3, 0], dashed: true }]);
    expect(preview?.dimensionLabel).toBe("6 m");
    expect(preview?.dimensionAnchor).toEqual([5, 3, 0]);

    // Click end point
    expectLineClose(mid.step({ kind: "point", point: [5, 3, 0] }), "line-id", [-1, 3, 0], [5, 3, 0]);

    // Typed half-length aimed along cursor
    expectLineClose(
      mid.step({ kind: "text", text: "2.5", cursor: [2, 7, 0] }),
      "line-id",
      [2, 0.5, 0],
      [2, 5.5, 0],
    );

    // Typed coordinates (relative)
    expectLineClose(
      mid.step({ kind: "text", text: "r1,2,0" }),
      "line-id",
      [1, 1, 0],
      [3, 5, 0],
    );

    // Degenerate zero-length guard
    expect(mid.step({ kind: "point", point: [2, 3, 0] })).toHaveProperty("error");

    // Undo back to midpoint prompt
    const undone = advance(mid, { kind: "text", text: "u" });
    expect(undone.points).toEqual([]);
  });

  it("LineVertical projects height along CPlane Z for clicks and signed typed lengths", () => {
    const topStart = commands.LineVertical.start("", context)!;
    expect(topStart.planePolicy).toBe("free");
    const base = advance(topStart, { kind: "point", point: [1, 2, 3] });
    expect(base.planePolicy).toBe("free");

    const preview = base.preview?.([9, 8, 7]);
    expect(preview?.guideLines).toEqual([{ from: [1, 2, 3], to: [1, 2, 7], dashed: true }]);
    expect(preview?.dimensionLabel).toBe("4 m");

    expectLineClose(base.step({ kind: "point", point: [9, 8, 7] }), "line-id", [1, 2, 3], [1, 2, 7]);
    expectLineClose(base.step({ kind: "text", text: "-2.5" }), "line-id", [1, 2, 3], [1, 2, 0.5]);
    expectLineClose(base.step({ kind: "text", text: "Length=500mm" }), "line-id", [1, 2, 3], [1, 2, 3.5]);
    expect(base.step({ kind: "text", text: "0" })).toHaveProperty("error");

    // World Front CPlane has Z axis = [0, -1, 0]
    const frontCtx = { id: "front-line", plane: WORLD_FRONT_CPLANE, units: "m" } as const;
    const fBase = advance(commands.LineVertical.start("", frontCtx)!, { kind: "point", point: [0, 0, 0] });
    expectLineClose(fBase.step({ kind: "text", text: "3" }), "front-line", [0, 0, 0], [0, -3, 0]);
  });

  it("LineAngled supports default 45° on Enter, typed degrees, clicked reference point, and length", () => {
    const s0 = commands.LineAngled.start("", context)!;
    const s1 = advance(s0, { kind: "point", point: [0, 0, 0] });
    const s2 = advance(s1, { kind: "point", point: [4, 0, 0] });
    expect(s2.canFinish).toBe(true);

    // Angle preview from reference point
    const pAngle = s2.preview?.([0, 5, 0]);
    expect(pAngle?.dimensionLabel).toBe("90.0°");
    expect(pAngle?.guideLines).toHaveLength(2);

    // Enter defaults to 45 degrees
    const s3Default = advance(s2, { kind: "finish" });
    const d = Math.SQRT1_2 * 10;
    expectLineClose(s3Default.step({ kind: "text", text: "10" }), "line-id", [0, 0, 0], [d, d, 0]);

    // Typed angle in degrees + typed length
    const s3Typed = advance(s2, { kind: "text", text: "30deg" });
    const pLen = s3Typed.preview?.([Math.cos(Math.PI / 6) * 5, Math.sin(Math.PI / 6) * 5, 0]);
    expect(pLen?.dimensionLabel).toBe("5 m");
    expectLineClose(
      s3Typed.step({ kind: "text", text: "6" }),
      "line-id",
      [0, 0, 0],
      [6 * Math.cos(Math.PI / 6), 6 * Math.sin(Math.PI / 6), 0],
    );

    // Click reference point (90°) + click end point projected onto ray
    const s3Click = advance(s2, { kind: "point", point: [0, 3, 0] });
    expectLineClose(s3Click.step({ kind: "point", point: [5, 7, 0] }), "line-id", [0, 0, 0], [0, 7, 0]);

    // Degenerate base direction guard
    expect(s1.step({ kind: "point", point: [0, 0, 0] })).toHaveProperty("error");

    // Undo restores previous step
    expect(advance(s3Default, { kind: "text", text: "u" }).canFinish).toBe(true);
  });

  it("LineBisector emits a line along the unit angle bisector and handles 180° opposite rays", () => {
    const s0 = commands.LineBisector.start("", context)!;
    const s1 = advance(s0, { kind: "point", point: [0, 0, 0] });
    const s2 = advance(s1, { kind: "point", point: [5, 0, 0] });
    const pMid = s2.preview?.([0, 5, 0]);
    expect(pMid?.guideLines).toHaveLength(3);

    const s3 = advance(s2, { kind: "point", point: [0, 5, 0] });
    const comp = Math.SQRT1_2 * 4;
    expectLineClose(s3.step({ kind: "text", text: "4" }), "line-id", [0, 0, 0], [comp, comp, 0]);

    // Click end point projected onto bisector
    expectLineClose(
      s3.step({ kind: "point", point: [Math.SQRT1_2 * 2, Math.SQRT1_2 * 2, 0] }),
      "line-id",
      [0, 0, 0],
      [Math.SQRT1_2 * 2, Math.SQRT1_2 * 2, 0],
    );

    // 180° straight angle bisector lies perpendicular to ray1 in CPlane (+Y)
    const opp = advance(s2, { kind: "point", point: [-5, 0, 0] });
    expectLineClose(opp.step({ kind: "text", text: "3" }), "line-id", [0, 0, 0], [0, 3, 0]);

    // Zero length guard
    expect(s3.step({ kind: "text", text: "0" })).toHaveProperty("error");
  });

  it("LineFourPoint projects p3 and p4 onto the infinite p1-p2 axis", () => {
    const s0 = commands.LineFourPoint.start("", context)!;
    expect(s0.planePolicy).toBe("free");
    const s1 = advance(s0, { kind: "point", point: [0, 0, 0] });
    expect(s1.step({ kind: "point", point: [0, 0, 0] })).toHaveProperty("error");

    const s2 = advance(s1, { kind: "point", point: [10, 0, 0] });
    const s3 = advance(s2, { kind: "point", point: [2, 5, 3] });
    const preview = s3.preview?.([8, -4, 1]);
    expect(preview?.dimensionLabel).toBe("6 m");
    expect(preview?.guideLines).toHaveLength(4);

    expectLineClose(s3.step({ kind: "point", point: [8, -4, 1] }), "line-id", [2, 0, 0], [8, 0, 0]);

    // Coincident projections rejected
    expect(s3.step({ kind: "point", point: [2, 99, -12] })).toHaveProperty("error");
  });

  it("LineThroughPt computes exact PCA best-fit line projected to min/max extent", () => {
    const s0 = commands.LineThroughPt.start("", context)!;
    expect(s0.planePolicy).toBe("free");
    expect(s0.canFinish).toBe(false);

    const s1 = advance(s0, { kind: "point", point: [0, 0, 0] });
    expect(s1.canFinish).toBe(false);
    expect(s1.step({ kind: "finish" })).toHaveProperty("error");

    // Exact 2-point line
    const s2 = advance(s1, { kind: "point", point: [3, 4, 0] });
    expect(s2.canFinish).toBe(true);
    expectLineClose(s2.step({ kind: "finish" }), "line-id", [0, 0, 0], [3, 4, 0]);

    // Symmetric scattered points around the X axis from x=0 to x=10
    const cloud: [number, number, number][] = [
      [0, 1, 0],
      [0, -1, 0],
      [5, 0.5, 0.5],
      [5, -0.5, -0.5],
      [10, 1, 0],
      [10, -1, 0],
    ];
    let draft = commands.LineThroughPt.start("", context)!;
    for (const pt of cloud) draft = advance(draft, { kind: "point", point: pt });
    const preview = draft.preview?.([10, 0, 0]);
    expect(preview?.dimensionLabel).toBe("10 m");
    expectLineClose(draft.step({ kind: "finish" }), "line-id", [0, 0, 0], [10, 0, 0]);

    // Undo and typed point
    const undone = advance(draft, { kind: "text", text: "u" });
    expect(undone.points).toHaveLength(5);

    // All coincident points rejected on finish
    const c1 = advance(commands.LineThroughPt.start("", context)!, { kind: "point", point: [1, 1, 1] });
    const c2 = advance(c1, { kind: "point", point: [1, 1, 1] });
    expect(c2.step({ kind: "finish" })).toHaveProperty("error");
  });
});
