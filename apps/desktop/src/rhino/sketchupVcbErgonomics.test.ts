import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, startInteractiveSession } from "./interactive";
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
});
