import { expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { resizeMeshToDimensions, transformCurveLocal } from "./arch";
import {
  validPolarCount,
  validPolarAngle,
  polarInput,
  polarCopyAngles,
  exactPolarQuarterTurn,
  exactPolarAngleStep,
} from "./arrayPolarInput";
import { arcPointOnPlane, centerArcOnPlane, readCenterArcDirection } from "./centerArc";
import { circularSamples, whatCurveLabel } from "./circularSamples";
import {
  sanitizeCommandInput,
  sanitizeCommandLine,
  normalizePastedCommandText,
  isInsideUnclosedQuote,
  isMacroLikeInput,
  isExactJsonCommandDraft,
} from "./commandInputSanitize";
import { WORLD_TOP_CPLANE, cplanePointToWorld, type CPlanePt } from "../viewport/cplane";

function mesh(): TriMeshData {
  return {
    id: "m",
    name: "box",
    layer: "Default",
    color: [1, 1, 1],
    positions: [[0, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 4]],
    normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1], [0, 0, 1]],
    indices: [],
    edges: [],
  };
}

it("resizeMeshToDimensions ignores non-positive/NaN dimensions and bad points", () => {
  const base = mesh();
  const resized = resizeMeshToDimensions(base, { width: 4, depth: 6, height: 8, baseElevation: 10 });
  const xs = resized.positions.map((p) => p[0]);
  expect(Math.max(...xs) - Math.min(...xs)).toBeCloseTo(4, 10);
  // zero/negative/NaN are ignored (factor 1), never collapse or NaN
  const untouched = resizeMeshToDimensions(base, { width: 0, depth: -3, height: NaN });
  expect(untouched.positions).toEqual(base.positions);
  const withNaNPoint: TriMeshData = {
    ...base,
    positions: [[NaN, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 4]],
  };
  const cleaned = resizeMeshToDimensions(withNaNPoint, { width: 4 });
  expect(cleaned.positions[0]![0]).toBeNaN();
  expect(resizeMeshToDimensions({ ...base, positions: [] } as TriMeshData, { width: 5 })).toBeTruthy();
});

it("transformCurveLocal handles non-finite options and points", () => {
  const curve: CurveData = {
    kind: "Polyline",
    closed: false,
    points: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 2, z: 3 }, { x: NaN, y: 1, z: 1 }],
  };
  const out = transformCurveLocal(curve, { scale: [2, 2, 2], translate: [1, 1, 1] } as any);
  expect(Number.isFinite(out.points[0]!.x)).toBe(true);
  expect(out.points[2]).toEqual({ x: NaN, y: 1, z: 1 });
  const idOut = transformCurveLocal(curve, null as any);
  expect(idOut.points.length).toBe(3);
});

it("arrayPolar helpers validate counts, angles and parsing", () => {
  expect(validPolarCount(2)).toBe(true);
  expect(validPolarCount(1)).toBe(false);
  expect(validPolarCount(1.5)).toBe(false);
  expect(validPolarCount(10001)).toBe(false);
  expect(validPolarAngle(0)).toBe(false);
  expect(validPolarAngle(361)).toBe(false);
  expect(validPolarAngle(-90)).toBe(true);
  expect(polarInput("count=5", 1)).toEqual({ angle: false, value: 5, commit: false });
  expect(polarInput("angle=90", 1)).toEqual({ angle: true, value: 90, commit: false });
  expect(polarInput("abc", 1)).toBeUndefined();
  expect(polarInput("5", 0)).toBeUndefined();
  expect(polarCopyAngles(4, 360)).toHaveLength(3);
  expect(polarCopyAngles(2, 180)).toEqual([180]);
  expect(polarCopyAngles(NaN as any, 90)).toEqual([]);
  expect(exactPolarQuarterTurn(4, 360, [1, 0, 0])).toBe(1);
  expect(exactPolarQuarterTurn(2, 180, [1, 0, 0])).toBe(2);
  expect(exactPolarAngleStep(4, 90, [0, 0, 1])).toBeCloseTo(Math.PI / 6, 10);
  expect(exactPolarAngleStep(2, 180, [0, 0, 0])).toBeUndefined();
  expect(exactPolarAngleStep(2, 180, null as any)).toBeUndefined();
});

it("centerArc rejects degenerate inputs and accepts a valid arc", () => {
  const frame = WORLD_TOP_CPLANE;
  const center: CPlanePt = [0, 0, 0];
  const start: CPlanePt = [2, 0, 0];
  const end: CPlanePt = [0, 2, 0];
  const arc = centerArcOnPlane(frame, center, start, end, "CCW");
  expect(arc).not.toBeNull();
  expect(arc!.radius).toBeCloseTo(2, 10);
  expect(centerArcOnPlane(frame, center, start, start, "CCW")).toBeNull();
  expect(centerArcOnPlane(frame, center, center, end, "CCW")).toBeNull();
  const off: CPlanePt = [0, 2, 0.01];
  expect(centerArcOnPlane(frame, center, start, off, "CCW")).toBeNull();
  expect(arcPointOnPlane(frame, [1, 1, 1])).toBe(false);
  expect(readCenterArcDirection("cw")).toBe("CW");
  expect(readCenterArcDirection("nope")).toBeUndefined();
  expect(centerArcOnPlane(null as any, center, start, end, "CCW")).toBeNull();
});

it("circularSamples recognizes circles and rejects non-circles", () => {
  const circle = Array.from({ length: 32 }, (_, i) => [
    Math.cos((i * Math.PI) / 16),
    Math.sin((i * Math.PI) / 16),
    0,
  ] as [number, number, number]);
  expect(circularSamples(circle)).toBe(true);
  const ellipse = circle.map(([x, y, z]) => [x * 2, y, z] as [number, number, number]);
  expect(circularSamples(ellipse)).toBe(false);
  expect(circularSamples(circle.slice(0, 2))).toBe(false);
  expect(circularSamples([[NaN, 0, 0], [1, 0, 0], [0, 1, 0]])).toBe(false);
  const c: CurveData = { kind: "Circle", closed: true, points: circle.map(([x, y, z]) => ({ x, y, z })) };
  expect(whatCurveLabel(c, false).type).toBe("Circle curve");
});

it("commandInputSanitize guards non-strings, hex colors and control chars", () => {
  expect(sanitizeCommandInput(42 as any)).toBe("");
  expect(isExactJsonCommandDraft(null as any)).toBe(false);
  expect(sanitizeCommandLine(123 as any)).toBe("");
  expect(normalizePastedCommandText(undefined as any)).toBe("");
  expect(isInsideUnclosedQuote(null as any)).toBe(false);
  expect(isMacroLikeInput(7 as any)).toBe(false);
  // unquoted 6-digit hex color is preserved, 3-letter word comment like #add is still stripped
  expect(stripCommentPreservesHex()).toBe(true);
  expect(normalizePastedCommandText("Box #add wall")).toBe("Box");
  expect(sanitizeCommandInput("a\tb\nc")).toBe("abc");
  expect(normalizePastedCommandText("_Box\n\nSphere")).toBe("_Box; Sphere");
  expect(isInsideUnclosedQuote('"ab"', 2)).toBe(true);
});

function stripCommentPreservesHex(): boolean {
  // Access via normalizePastedCommandText path is indirect; test strip by pasting a macro line with hex.
  return normalizePastedCommandText("Color #ff0000\nSphere").includes("#ff0000");
}