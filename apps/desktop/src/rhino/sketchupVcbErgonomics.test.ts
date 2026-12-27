import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession } from "./interactive";
import { interactiveAffine } from "./interactiveAffine";

const L = "Default";

describe("SketchUp VCB ergonomics & Move Copy=Yes", () => {
  it("supports Move Copy=No default and toggles Copy=Yes via 'c' or 'Copy=Yes'", () => {
    const start = startInteractiveSession("Move", {}, ["box-1"]);
    expect(start.options.Copy).toBe("No");

    const base = applyInteractivePoint(start, [0, 0, 0], L, []).session!;
    const moved = applyInteractivePoint(base, [2, 0, 0], L, []);
    expect(moved.status).toBe("commit");
    expect(moved.transformAction?.copy).toBe(false);
    expect(interactiveAffine(moved.transformAction!)?.copy).toBe(false);

    const toggled = applyInteractiveTextInput(base, "c", [2, 0, 0], L, []);
    expect(toggled.status).toBe("continue");
    expect(toggled.session?.options.Copy).toBe("Yes");
    const copied = applyInteractivePoint(toggled.session!, [3, 0, 0], L, []);
    expect(copied.status).toBe("commit");
    expect(copied.transformAction?.copy).toBe(true);
    expect(copied.transformAction?.translate).toEqual([3, 0, 0]);
    expect(interactiveAffine(copied.transformAction!)?.copy).toBe(true);
  });

  it("parses unit-aware Rectangle W, D pairs in mm, cm, m, ft and document units", () => {
    const cases: Array<[string, "m" | "mm", number, number]> = [
      ["3000mm, 2000mm", "m", 3, 2],
      ["4m, 3m", "mm", 4, 3],
      ["500cm 300cm", "m", 5, 3],
      ["10ft, 8ft", "m", 3.048, 2.4384],
      ["3000, 2000", "mm", 3, 2],
    ];
    for (const [input, unit, expectedW, expectedD] of cases) {
      const s = applyInteractivePoint(startInteractiveSession("Rectangle", {}, []), [0, 0, 0], L, [], unit).session!;
      const out = applyInteractiveTextInput(s, input, [1, 1, 0], L, [], unit);
      expect(out.status).toBe("commit");
      const pts = out.newCurves![0]!.points;
      const xs = pts.map((p) => p.x), ys = pts.map((p) => p.y);
      expect(Math.max(...xs) - Math.min(...xs)).toBeCloseTo(expectedW, 4);
      expect(Math.max(...ys) - Math.min(...ys)).toBeCloseTo(expectedD, 4);
    }
  });

  it("accepts unit-aware radius and Ns sides shorthand for Circle and Polygon", () => {
    const polyStart = startInteractiveSession("Polygon", {}, []);
    const poly8 = applyInteractiveTextInput(polyStart, "8s", [0, 0, 0], L, []).session!;
    expect(poly8.options.NumSides).toBe("8");
    const polyBad = applyInteractiveTextInput(polyStart, "2s", [0, 0, 0], L, []);
    expect(polyBad.session?.options.NumSides).toBe("6");
    const polyBig = applyInteractiveTextInput(polyStart, "200s", [0, 0, 0], L, []);
    expect(polyBig.session?.options.NumSides).toBe("6");

    const polyCenter = applyInteractivePoint(poly8, [0, 0, 0], L, []).session!;
    const polyOut = applyInteractiveTextInput(polyCenter, "500mm", [1, 0, 0], L, [], "m");
    expect(polyOut.status).toBe("commit");
    expect(polyOut.newCurves![0]!.points).toHaveLength(8);
    expect(polyOut.newCurves![0]!.points[0]!.x).toBeCloseTo(0.5, 6);

    const circle24 = applyInteractiveTextInput(startInteractiveSession("Circle", {}, []), "24s", [0, 0, 0], L, []).session!;
    const circleCenter = applyInteractivePoint(circle24, [0, 0, 0], L, []).session!;
    const circleOut = applyInteractiveTextInput(circleCenter, "200cm", [1, 0, 0], L, [], "m");
    expect(circleOut.status).toBe("commit");
    expect(circleOut.newCurves![0]!.points.length).toBe(24);
    expect(Math.hypot(circleOut.newCurves![0]!.points[0]!.x, circleOut.newCurves![0]!.points[0]!.y)).toBeCloseTo(2, 6);
  });

  it("accepts degree suffixes on Rotate and Rotate3D with Copy=Yes/No", () => {
    const rotBase = applyInteractivePoint(startInteractiveSession("Rotate", { Copy: "Yes" }, ["m1"]), [0, 0, 0], L, []).session!;
    for (const [input, expected] of [["45°", 45], ["-90deg", -90], ["30 deg", 30]] as const) {
      const out = applyInteractiveTextInput(rotBase, input, [1, 0, 0], L, []);
      expect(out.status).toBe("commit");
      expect(out.transformAction?.rotateDegZ).toBeCloseTo(expected, 9);
      expect(out.transformAction?.copy).toBe(true);
    }
    const r3d0 = applyInteractivePoint(startInteractiveSession("Rotate3D", {}, ["m1"]), [0, 0, 0], L, []).session!;
    const r3d1 = applyInteractivePoint(r3d0, [0, 0, 1], L, []).session!;
    const r3dOut = applyInteractiveTextInput(r3d1, "60°", [1, 0, 0], L, []);
    expect(r3dOut.status).toBe("commit");
    expect(r3dOut.transformAction?.rotateDegZ).toBeCloseTo(60, 9);
    expect(r3dOut.transformAction?.copy).toBe(false);
  });

  it("supports Rectangle _3Point (angled XY, 3D tilted, live preview, VCB edge + width)", () => {
    const s0 = startInteractiveSession("Rectangle", { "3Point": "Yes" }, []);
    expect(s0.prompt).toBe("Start of edge:");

    const s1 = applyInteractivePoint(s0, [0, 0, 0], L, []).session!;
    expect(s1.prompt).toBe("End of edge or length:");

    const s2 = applyInteractivePoint(s1, [3, 4, 0], L, []).session!;
    expect(s2.prompt).toBe("Width point or width:");

    // Live preview at step 2 matches commit geometry.
    const preview = computeInteractivePreview(s2, [0, 2, 0], [], []);
    expect(preview.curves).toHaveLength(1);
    const out = applyInteractivePoint(s2, [0, 2, 0], L, []);
    expect(out.status).toBe("commit");
    const pts = out.newCurves![0]!.points;
    expect(out.newCurves![0]!.closed).toBe(true);
    expect(pts).toHaveLength(4);
    expect(preview.curves[0]!.points).toEqual(pts);
    const e1 = [pts[1]!.x - pts[0]!.x, pts[1]!.y - pts[0]!.y, pts[1]!.z - pts[0]!.z];
    const e2 = [pts[3]!.x - pts[0]!.x, pts[3]!.y - pts[0]!.y, pts[3]!.z - pts[0]!.z];
    expect(e1[0]! * e2[0]! + e1[1]! * e2[1]! + e1[2]! * e2[2]!).toBeCloseTo(0, 9);

    // 3D tilted edge + width
    const t1 = applyInteractivePoint(s0, [0, 0, 0], L, []).session!;
    const t2 = applyInteractivePoint(t1, [3, 0, 4], L, []).session!;
    const tOut = applyInteractivePoint(t2, [0, 2, 0], L, []);
    expect(tOut.status).toBe("commit");
    const tPts = tOut.newCurves![0]!.points;
    expect(Math.hypot(tPts[1]!.x - tPts[0]!.x, tPts[1]!.y - tPts[0]!.y, tPts[1]!.z - tPts[0]!.z)).toBeCloseTo(5, 9);
    expect(Math.hypot(tPts[3]!.x - tPts[0]!.x, tPts[3]!.y - tPts[0]!.y, tPts[3]!.z - tPts[0]!.z)).toBeCloseTo(2, 9);

    // VCB 5000mm edge + 2000mm perpendicular width
    const v1 = applyInteractivePoint(s0, [0, 0, 0], L, [], "m").session!;
    const v2 = applyInteractiveTextInput(v1, "5000mm", [1, 0, 0], L, [], "m").session!;
    expect(v2.pickedPoints[1]).toEqual([5, 0, 0]);
    const vOut = applyInteractiveTextInput(v2, "2000mm", [2, 1, 0], L, [], "m");
    expect(vOut.status).toBe("commit");
    const vPts = vOut.newCurves![0]!.points;
    expect(vPts[1]!.x).toBeCloseTo(5, 9);
    expect(vPts[2]!.y).toBeCloseTo(2, 9);
  });

  it("supports Arc _StartPoint _ThroughPoint (preview matches commit and passes through middle pick)", () => {
    const s0 = startInteractiveSession("Arc", { ThroughPoint: "Yes" }, []);
    expect(s0.prompt).toBe("Start point of arc:");

    const s1 = applyInteractivePoint(s0, [-1, 0, 0], L, []).session!;
    expect(s1.prompt).toBe("Point on arc:");

    const s2 = applyInteractivePoint(s1, [0, 1, 0], L, []).session!;
    expect(s2.prompt).toBe("End point of arc:");

    const preview = computeInteractivePreview(s2, [1, 0, 0], [], []);
    expect(preview.curves).toHaveLength(1);
    const out = applyInteractivePoint(s2, [1, 0, 0], L, []);
    expect(out.status).toBe("commit");
    const pts = out.newCurves![0]!.points;
    expect(preview.curves[0]!.points).toEqual(pts);
    expect(pts[0]!.x).toBeCloseTo(-1, 6);
    expect(pts[0]!.y).toBeCloseTo(0, 6);
    expect(pts[pts.length - 1]!.x).toBeCloseTo(1, 6);
    expect(pts[pts.length - 1]!.y).toBeCloseTo(0, 6);
    const midDist = Math.min(...pts.map((p) => Math.hypot(p.x - 0, p.y - 1, p.z)));
    expect(midDist).toBeLessThan(0.05);
  });
});
