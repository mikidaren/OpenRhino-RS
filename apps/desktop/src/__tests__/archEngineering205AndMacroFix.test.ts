import { describe, expect, it } from "vitest";
import { buildCatalog, sv, vecPin } from "../core/blueprint/catalog";
import { evaluateV9Node } from "../core/blueprint/v9Eval";
import { makeBox } from "../core/geometry/meshBuilders";
import { parseRhinoMacro } from "../rhino/macroRunner";
import {
  COMMAND_INPUT_FILTER,
  isInsideUnclosedQuote,
  isMacroLikeInput,
  normalizePastedCommandText,
  sanitizeCommandInput,
} from "../rhino/commandInputSanitize";
import { computeQuantityTakeoff, downloadTakeoffCsv, formatTakeoffCsv } from "../core/takeoffCsv";
import type { ArchObjectProps, CurveData, PinValue, TriMeshData, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* helpers                                                             */
/* ------------------------------------------------------------------ */

function curvePin(points: Vec3[], closed = true): PinValue {
  const value: CurveData = { points, closed, kind: "Polyline" };
  return { kind: "Curve", value };
}

function rect(x0: number, y0: number, x1: number, y1: number, z = 0): PinValue {
  return curvePin([
    { x: x0, y: y0, z }, { x: x1, y: y0, z },
    { x: x1, y: y1, z }, { x: x0, y: y1, z },
  ]);
}

function curvesOf(out: Record<string, PinValue> | null, id = "curves"): CurveData[] {
  const v = out?.[id];
  if (!v || v.kind !== "CurveList") throw new Error(`expected CurveList ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function curveOf(out: Record<string, PinValue> | null, id = "curve"): CurveData {
  const v = out?.[id];
  if (!v || v.kind !== "Curve") throw new Error(`expected Curve ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function fnum(out: Record<string, PinValue> | null, id: string): number {
  const v = out?.[id];
  if (!v || v.kind !== "Float") throw new Error(`expected Float ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function bval(out: Record<string, PinValue> | null, id: string): boolean {
  const v = out?.[id];
  if (!v || v.kind !== "Bool") throw new Error(`expected Bool ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function vecOf(out: Record<string, PinValue> | null, id: string): Vec3 {
  const v = out?.[id];
  if (!v || v.kind !== "Vec3") throw new Error(`expected Vec3 ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function geomOf(out: Record<string, PinValue> | null, id = "geometry"): TriMeshData {
  const v = out?.[id];
  if (!v || v.kind !== "Geometry") throw new Error(`expected Geometry ${id}, got ${JSON.stringify(v)}`);
  return v.value;
}

function polygonArea(points: Vec3[]): number {
  let total = 0;
  for (let i = 0; i < points.length; i += 1) {
    const a = points[i] as Vec3;
    const b = points[(i + 1) % points.length] as Vec3;
    total += a.x * b.y - b.x * a.y;
  }
  return Math.abs(total / 2);
}

function meshBounds(mesh: TriMeshData): { min: [number, number, number]; max: [number, number, number] } {
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let i = 0; i < 3; i += 1) {
      if ((p[i] as number) < min[i]) min[i] = p[i] as number;
      if ((p[i] as number) > max[i]) max[i] = p[i] as number;
    }
  }
  return { min, max };
}

const NEW_KINDS = [
  "curve.boolean_2d",
  "curve.offset_2d_miter",
  "math.section_props_2d",
  "curve.shadow_footprint",
  "solid.code_stair_run",
] as const;

/* ------------------------------------------------------------------ */
/* 205-node catalog parity                                             */
/* ------------------------------------------------------------------ */

describe("Q-19B catalog parity (205 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 205 nodes", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(205);
  });

  it("has no duplicate kinds", () => {
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 5 new kinds exactly once, pure, with the right category", () => {
    const kinds = catalog.map((s) => s.kind);
    const expected: Record<string, string> = {
      "curve.boolean_2d": "Curve",
      "curve.offset_2d_miter": "Curve",
      "math.section_props_2d": "Math",
      "curve.shadow_footprint": "Curve",
      "solid.code_stair_run": "Solid",
    };
    for (const kind of NEW_KINDS) {
      expect(kinds.filter((k) => k === kind), kind).toHaveLength(1);
      expect(byKind.get(kind)?.category, kind).toBe(expected[kind]);
      expect(byKind.get(kind)?.is_pure, kind).toBe(true);
    }
  });

  it("dispatches all 5 new kinds through evaluateV9Node (and rejects unknown kinds)", () => {
    for (const kind of NEW_KINDS) {
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("no.such_node", {})).toBeNull();
  });

  it("registers curve.boolean_2d pins with the union default", () => {
    const spec = byKind.get("curve.boolean_2d");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["curve_a", "curve_b", "operation"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Curve", "Curve", "String"]);
    expect(spec?.inputs[2]?.default_value).toEqual(sv("union"));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["curves"]);
  });

  it("registers curve.offset_2d_miter pins with distance/miter_limit defaults", () => {
    const spec = byKind.get("curve.offset_2d_miter");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["curve", "distance", "miter_limit"]);
    expect(spec?.inputs[1]?.default_value).toEqual({ kind: "Float", value: 0.5 });
    expect(spec?.inputs[2]?.default_value).toEqual({ kind: "Float", value: 4.0 });
    expect(spec?.outputs.map((p) => p.id)).toEqual(["curve"]);
  });

  it("registers math.section_props_2d pins and outputs", () => {
    const spec = byKind.get("math.section_props_2d");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["curve"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual([
      "area", "perimeter", "centroid", "ixx", "iyy", "section_modulus_x", "section_modulus_y",
    ]);
  });

  it("registers curve.shadow_footprint pins with the default sun direction", () => {
    const spec = byKind.get("curve.shadow_footprint");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "sun_dir", "ground_z"]);
    expect(spec?.inputs[1]?.default_value).toEqual(vecPin(0.5, -0.5, 1.0));
    expect(spec?.inputs[2]?.default_value).toEqual({ kind: "Float", value: 0.0 });
    expect(spec?.outputs.map((p) => p.id)).toEqual(["curves", "area"]);
  });

  it("registers solid.code_stair_run pins, defaults and outputs", () => {
    const spec = byKind.get("solid.code_stair_run");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["width", "rise", "tread", "steps", "landing_depth"]);
    expect(spec?.inputs[0]?.default_value).toEqual({ kind: "Float", value: 1.2 });
    expect(spec?.inputs[1]?.default_value).toEqual({ kind: "Float", value: 0.17 });
    expect(spec?.inputs[2]?.default_value).toEqual({ kind: "Float", value: 0.29 });
    expect(spec?.inputs[3]?.default_value).toEqual({ kind: "Int", value: 12 });
    expect(spec?.inputs[4]?.default_value).toEqual({ kind: "Float", value: 1.5 });
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry", "blondel", "compliant"]);
  });
});

/* ------------------------------------------------------------------ */
/* curve.boolean_2d                                                    */
/* ------------------------------------------------------------------ */

describe("curve.boolean_2d", () => {
  const a = rect(0, 0, 4, 3);
  const b = rect(2, 1, 6, 4);

  it("unions overlapping rectangles into one loop of area 20", () => {
    const curves = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: a, curve_b: b, operation: sv("union"),
    }));
    expect(curves).toHaveLength(1);
    expect(curves[0]?.closed).toBe(true);
    expect(polygonArea(curves[0]?.points ?? [])).toBeCloseTo(20, 6);
  });

  it("intersects overlapping rectangles into one loop of area 4", () => {
    const curves = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: a, curve_b: b, operation: sv("intersection"),
    }));
    expect(curves).toHaveLength(1);
    expect(polygonArea(curves[0]?.points ?? [])).toBeCloseTo(4, 6);
  });

  it("subtracts b from a (difference) leaving area 8", () => {
    const curves = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: a, curve_b: b, operation: sv("difference"),
    }));
    expect(curves).toHaveLength(1);
    expect(polygonArea(curves[0]?.points ?? [])).toBeCloseTo(8, 6);
    const xs = (curves[0]?.points ?? []).map((p) => p.x);
    expect(Math.max(...xs)).toBeLessThanOrEqual(4);
  });

  it("unions disjoint rectangles into two loops", () => {
    const curves = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: rect(0, 0, 2, 2), curve_b: rect(5, 5, 7, 7), operation: sv("union"),
    }));
    expect(curves).toHaveLength(2);
    expect(curves.reduce((s, c) => s + polygonArea(c.points), 0)).toBeCloseTo(8, 6);
  });

  it("returns no curves when an operand is empty", () => {
    const curves = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: a,
      curve_b: curvePin([], false),
      operation: sv("union"),
    }));
    expect(curves).toHaveLength(0);
  });

  it("handles containment: inner rectangle union/intersection", () => {
    const outer = rect(0, 0, 10, 10);
    const inner = rect(2, 2, 4, 4);
    const union = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: outer, curve_b: inner, operation: sv("union"),
    }));
    expect(union).toHaveLength(1);
    expect(polygonArea(union[0]?.points ?? [])).toBeCloseTo(100, 6);
    const inter = curvesOf(evaluateV9Node("curve.boolean_2d", {
      curve_a: outer, curve_b: inner, operation: sv("intersection"),
    }));
    expect(inter).toHaveLength(1);
    expect(polygonArea(inter[0]?.points ?? [])).toBeCloseTo(4, 6);
  });
});

/* ------------------------------------------------------------------ */
/* curve.offset_2d_miter                                               */
/* ------------------------------------------------------------------ */

describe("curve.offset_2d_miter", () => {
  const square = rect(0, 0, 4, 4);

  it("expands a closed square outward by the distance with sharp miters", () => {
    const curve = curveOf(evaluateV9Node("curve.offset_2d_miter", {
      curve: square,
      distance: { kind: "Float", value: 0.5 },
      miter_limit: { kind: "Float", value: 4.0 },
    }));
    expect(curve.closed).toBe(true);
    expect(curve.points).toHaveLength(4);
    expect(polygonArea(curve.points)).toBeCloseTo(25, 6);
    expect(curve.points.some((p) => Math.abs(p.x + 0.5) < 1e-9 && Math.abs(p.y + 0.5) < 1e-9)).toBe(true);
  });

  it("shrinks a closed square inward for a negative distance", () => {
    const curve = curveOf(evaluateV9Node("curve.offset_2d_miter", {
      curve: square,
      distance: { kind: "Float", value: -0.5 },
      miter_limit: { kind: "Float", value: 4.0 },
    }));
    expect(polygonArea(curve.points)).toBeCloseTo(9, 6);
  });

  it("bevels corners whose miter exceeds miter_limit", () => {
    const curve = curveOf(evaluateV9Node("curve.offset_2d_miter", {
      curve: square,
      distance: { kind: "Float", value: 0.5 },
      miter_limit: { kind: "Float", value: 1.0 },
    }));
    expect(curve.points.length).toBeGreaterThan(4);
    // Bevel points sit on the edge-offset lines, not at the miter diagonal.
    expect(curve.points.some((p) => Math.abs(p.x + 0.5) < 1e-9 && Math.abs(p.y) < 1e-9)).toBe(true);
    expect(curve.points.some((p) => Math.abs(p.x + 0.5) < 1e-9 && Math.abs(p.y + 0.5) < 1e-9)).toBe(false);
  });

  it("offsets an open eastward polyline to its left (north)", () => {
    const line = curvePin([{ x: 0, y: 0, z: 0 }, { x: 10, y: 0, z: 0 }], false);
    const curve = curveOf(evaluateV9Node("curve.offset_2d_miter", {
      curve: line,
      distance: { kind: "Float", value: 0.5 },
      miter_limit: { kind: "Float", value: 4.0 },
    }));
    expect(curve.closed).toBe(false);
    expect(curve.points).toHaveLength(2);
    for (const p of curve.points) expect(p.y).toBeCloseTo(0.5, 9);
  });

  it("is the identity for zero distance", () => {
    const curve = curveOf(evaluateV9Node("curve.offset_2d_miter", {
      curve: square,
      distance: { kind: "Float", value: 0 },
      miter_limit: { kind: "Float", value: 4.0 },
    }));
    expect(curve.points).toHaveLength(4);
    expect(polygonArea(curve.points)).toBeCloseTo(16, 6);
  });
});

/* ------------------------------------------------------------------ */
/* math.section_props_2d                                               */
/* ------------------------------------------------------------------ */

describe("math.section_props_2d", () => {
  it("computes exact properties of a centred 10x4 rectangle", () => {
    const out = evaluateV9Node("math.section_props_2d", { curve: rect(-5, -2, 5, 2) });
    expect(fnum(out, "area")).toBeCloseTo(40, 6);
    expect(fnum(out, "perimeter")).toBeCloseTo(28, 6);
    const centroid = vecOf(out, "centroid");
    expect(centroid.x).toBeCloseTo(0, 9);
    expect(centroid.y).toBeCloseTo(0, 9);
    expect(fnum(out, "ixx")).toBeCloseTo((10 * 4 ** 3) / 12, 6);
    expect(fnum(out, "iyy")).toBeCloseTo((4 * 10 ** 3) / 12, 6);
    expect(fnum(out, "section_modulus_x")).toBeCloseTo((10 * 4 ** 3) / 12 / 2, 6);
    expect(fnum(out, "section_modulus_y")).toBeCloseTo((4 * 10 ** 3) / 12 / 5, 6);
  });

  it("reports the centroid of a shifted rectangle and centroidal moments", () => {
    const out = evaluateV9Node("math.section_props_2d", { curve: rect(10, 0, 20, 4) });
    const centroid = vecOf(out, "centroid");
    expect(centroid.x).toBeCloseTo(15, 9);
    expect(centroid.y).toBeCloseTo(2, 9);
    expect(fnum(out, "area")).toBeCloseTo(40, 6);
    expect(fnum(out, "ixx")).toBeCloseTo((10 * 4 ** 3) / 12, 6);
    expect(fnum(out, "iyy")).toBeCloseTo((4 * 10 ** 3) / 12, 6);
  });

  it("computes area, perimeter and centroid of a right triangle", () => {
    const tri = curvePin([
      { x: 0, y: 0, z: 0 }, { x: 6, y: 0, z: 0 }, { x: 0, y: 3, z: 0 },
    ]);
    const out = evaluateV9Node("math.section_props_2d", { curve: tri });
    expect(fnum(out, "area")).toBeCloseTo(9, 6);
    expect(fnum(out, "perimeter")).toBeCloseTo(9 + Math.sqrt(45), 6);
    const centroid = vecOf(out, "centroid");
    expect(centroid.x).toBeCloseTo(2, 9);
    expect(centroid.y).toBeCloseTo(1, 9);
  });

  it("preserves section moments at survey coordinates", () => {
    const x = 500000, y = 4500000;
    const out = evaluateV9Node("math.section_props_2d", { curve: rect(x, y, x + 2, y + 1, 7) });
    expect(fnum(out, "ixx")).toBeCloseTo(1 / 6, 10);
    expect(fnum(out, "iyy")).toBeCloseTo(2 / 3, 10);
    expect(fnum(out, "section_modulus_x")).toBeCloseTo(1 / 3, 10);
    expect(vecOf(out, "centroid")).toEqual({ x: x + 1, y: y + 0.5, z: 7 });
  });

  it("returns zeroes for an empty curve", () => {
    const out = evaluateV9Node("math.section_props_2d", { curve: curvePin([], false) });
    expect(fnum(out, "area")).toBe(0);
    expect(fnum(out, "perimeter")).toBe(0);
    expect(fnum(out, "ixx")).toBe(0);
    expect(fnum(out, "iyy")).toBe(0);
    expect(fnum(out, "section_modulus_x")).toBe(0);
    expect(fnum(out, "section_modulus_y")).toBe(0);
  });
});

/* ------------------------------------------------------------------ */
/* curve.shadow_footprint                                              */
/* ------------------------------------------------------------------ */

describe("curve.shadow_footprint", () => {
  const box = (): PinValue => ({ kind: "Geometry", value: makeBox(2, 2, 2, { x: 0, y: 0, z: 1 }) });

  it("projects a box straight down to a 2x2 footprint at ground level", () => {
    const out = evaluateV9Node("curve.shadow_footprint", {
      geometry: box(),
      sun_dir: vecPin(0, 0, 1),
      ground_z: { kind: "Float", value: 0 },
    });
    const curves = curvesOf(out);
    expect(fnum(out, "area")).toBeCloseTo(4, 6);
    expect(curves).toHaveLength(1);
    expect(curves[0]?.closed).toBe(true);
    for (const p of curves[0]?.points ?? []) expect(p.z).toBe(0);
  });

  it("shears the footprint along -sun_dir for a slanted sun (area 8)", () => {
    const out = evaluateV9Node("curve.shadow_footprint", {
      geometry: box(),
      sun_dir: vecPin(0.5, -0.5, 1),
      ground_z: { kind: "Float", value: 0 },
    });
    expect(fnum(out, "area")).toBeCloseTo(8, 6);
    const curves = curvesOf(out);
    expect(curves).toHaveLength(1);
    const xs = (curves[0]?.points ?? []).map((p) => p.x);
    expect(Math.min(...xs)).toBeCloseTo(-2, 9);
  });

  it("preserves shadow area and placement when the same sun vector is scaled down", () => {
    const out = evaluateV9Node("curve.shadow_footprint", {
      geometry: box(),
      sun_dir: vecPin(5e-14, -5e-14, 1e-13),
    });
    expect(fnum(out, "area")).toBeCloseTo(8, 6);
    expect(Math.min(...(curvesOf(out)[0]?.points ?? []).map(p => p.x))).toBeCloseTo(-2, 9);
  });

  it("lands on a raised ground plane when ground_z is set", () => {
    const out = evaluateV9Node("curve.shadow_footprint", {
      geometry: box(),
      sun_dir: vecPin(0, 0, 1),
      ground_z: { kind: "Float", value: 1 },
    });
    expect(fnum(out, "area")).toBeCloseTo(4, 6);
    for (const p of curvesOf(out)[0]?.points ?? []) expect(p.z).toBe(1);
  });

  it("returns no curves and zero area for empty geometry", () => {
    const out = evaluateV9Node("curve.shadow_footprint", {});
    expect(curvesOf(out)).toHaveLength(0);
    expect(fnum(out, "area")).toBe(0);
  });
});

/* ------------------------------------------------------------------ */
/* solid.code_stair_run                                                */
/* ------------------------------------------------------------------ */

describe("solid.code_stair_run", () => {
  const run = (extra: Record<string, PinValue>): Record<string, PinValue> | null =>
    evaluateV9Node("solid.code_stair_run", extra);

  it("the defaults are code compliant with Blondel 0.63", () => {
    const out = run({});
    expect(fnum(out, "blondel")).toBeCloseTo(0.63, 9);
    expect(bval(out, "compliant")).toBe(true);
  });

  it("builds a run spanning steps*tread + landing, width and total rise", () => {
    const mesh = geomOf(run({}));
    expect(mesh.indices.length).toBeGreaterThan(0);
    for (const p of mesh.positions) {
      expect(Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2])).toBe(true);
    }
    const b = meshBounds(mesh);
    expect(b.max[0] - b.min[0]).toBeCloseTo(12 * 0.29 + 1.5, 6);
    expect(b.max[1] - b.min[1]).toBeCloseTo(1.2, 6);
    expect(b.max[2] - b.min[2]).toBeCloseTo(12 * 0.17, 6);
  });

  it("flags a steep, short-tread run non-compliant", () => {
    const out = run({
      rise: { kind: "Float", value: 0.3 },
      tread: { kind: "Float", value: 0.2 },
    });
    expect(fnum(out, "blondel")).toBeCloseTo(0.8, 9);
    expect(bval(out, "compliant")).toBe(false);
  });

  it("flags an excessively narrow run non-compliant", () => {
    const out = run({ width: { kind: "Float", value: 0.5 } });
    expect(bval(out, "compliant")).toBe(false);
  });

  it("omits the landing block when landing_depth is zero", () => {
    const mesh = geomOf(run({
      steps: { kind: "Int", value: 3 },
      landing_depth: { kind: "Float", value: 0 },
    }));
    const b = meshBounds(mesh);
    expect(b.max[0] - b.min[0]).toBeCloseTo(3 * 0.29, 6);
    expect(b.max[2] - b.min[2]).toBeCloseTo(3 * 0.17, 6);
  });
});

/* ------------------------------------------------------------------ */
/* commandInputSanitize + macro preservation                           */
/* ------------------------------------------------------------------ */

describe("commandInputSanitize", () => {
  it("strips CJK/non-ASCII but keeps plain ASCII commands", () => {
    expect(sanitizeCommandInput("Box方框")).toBe("Box");
    expect(sanitizeCommandInput("_Box Width=10 高度=20")).toBe("_Box Width=10 =20");
    expect(COMMAND_INPUT_FILTER.test("方")).toBe(true);
  });

  it("keeps every macro character: ; space quotes # backslash parens", () => {
    const macro = `_Box; _SelAll "a;b" # note \\path (10,0,5) @x`;
    expect(sanitizeCommandInput(macro)).toBe(macro);
  });

  it("removes control characters such as tabs", () => {
    expect(sanitizeCommandInput("a\tb\nc")).toBe("abc");
  });

  it("preserves the _Box; _SelAll macro verbatim end to end", () => {
    expect(sanitizeCommandInput("_Box; _SelAll")).toBe("_Box; _SelAll");
    const normalized = normalizePastedCommandText("_Box\n_SelAll");
    expect(normalized).toBe("_Box; _SelAll");
    expect(parseRhinoMacro(normalized)).toEqual(["Box", "SelAll"]);
    expect(parseRhinoMacro(sanitizeCommandInput("_Box; _SelAll"))).toEqual(["Box", "SelAll"]);
  });

  it("normalizes CRLF pastes to macro separators", () => {
    expect(normalizePastedCommandText("_Box\r\n_SelAll\r\nSphere")).toBe("_Box; _SelAll; Sphere");
  });

  it("collapses repeated empty lines in pasted text", () => {
    expect(normalizePastedCommandText("_Box\n\n\nSphere")).toBe("_Box; Sphere");
    expect(normalizePastedCommandText("_Box\r\n\r\nSphere\n")).toBe("_Box; Sphere");
  });

  it("normalizes CR-only pastes and drops a trailing separator", () => {
    expect(normalizePastedCommandText("Box\rSphere\n")).toBe("Box; Sphere");
  });

  it("sanitizes CJK characters out of pasted macros", () => {
    expect(normalizePastedCommandText("Box方\nSphere圈")).toBe("Box; Sphere");
  });

  it("detects unclosed quotes for the spacebar rule", () => {
    expect(isInsideUnclosedQuote('Text "hello world')).toBe(true);
    expect(isInsideUnclosedQuote('Text "hello world"')).toBe(false);
    expect(isInsideUnclosedQuote("Text 'hello")).toBe(true);
    expect(isInsideUnclosedQuote("")).toBe(false);
    expect(isInsideUnclosedQuote("Box")).toBe(false);
  });

  it("respects the caret position for unclosed quotes", () => {
    const text = '"ab"';
    expect(isInsideUnclosedQuote(text, 2)).toBe(true);
    expect(isInsideUnclosedQuote(text, 4)).toBe(false);
    expect(isInsideUnclosedQuote(text, 0)).toBe(false);
  });

  it("treats backslash-escaped quotes as still inside the quote", () => {
    expect(isInsideUnclosedQuote('"a\\" b')).toBe(true);
    expect(isInsideUnclosedQuote('"a\\" b"')).toBe(false);
  });

  it("classifies macro-like input", () => {
    expect(isMacroLikeInput("_Box; _SelAll")).toBe(true);
    expect(isMacroLikeInput("Box Width=10")).toBe(true);
    expect(isMacroLikeInput("Box\nSphere")).toBe(true);
    expect(isMacroLikeInput("Box")).toBe(false);
    expect(isMacroLikeInput("")).toBe(false);
    expect(isMacroLikeInput("   ")).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* takeoffCsv                                                          */
/* ------------------------------------------------------------------ */

describe("takeoffCsv", () => {
  const wallProps = (over: Partial<ArchObjectProps> = {}): ArchObjectProps => ({
    category: "Wall",
    level: "L1",
    baseOffset: 0,
    topOffset: 0,
    mark: "W-101",
    comments: "",
    materialId: "concrete",
    ...over,
  });

  const slab = (): TriMeshData => makeBox(10, 10, 2, { x: 0, y: 0, z: 1 });

  it("computes one row per mesh with footprint, surface area and volume", () => {
    const mesh = slab();
    mesh.id = "m1";
    mesh.name = "Slab A";
    mesh.layer = "Walls";
    const summary = computeQuantityTakeoff([mesh], { m1: wallProps() }, "m");
    expect(summary.rows).toHaveLength(1);
    const row = summary.rows[0] as (typeof summary.rows)[number];
    expect(row.name).toBe("Slab A");
    expect(row.layer).toBe("Walls");
    expect(row.category).toBe("Wall");
    expect(row.level).toBe("L1");
    expect(row.mark).toBe("W-101");
    expect(row.material).toBe("concrete");
    expect(row.triangles).toBe(12);
    expect(row.width).toBeCloseTo(10, 9);
    expect(row.depth).toBeCloseTo(10, 9);
    expect(row.height).toBeCloseTo(2, 9);
    expect(row.baseElevation).toBeCloseTo(0, 9);
    expect(row.footprintArea).toBeCloseTo(100, 9);
    expect(row.surfaceArea).toBeCloseTo(280, 9);
    expect(row.volume).toBeCloseTo(200, 9);
  });

  it("falls back to Generic/default arch props when the map has no entry", () => {
    const mesh = slab();
    mesh.id = "m9";
    const summary = computeQuantityTakeoff([mesh], {}, "m");
    const row = summary.rows[0] as (typeof summary.rows)[number];
    expect(row.category).toBe("Generic");
    expect(row.material).toBe("default");
    expect(row.level).toBe("");
    expect(row.mark).toBe("");
  });

  it("groups subtotals by layer and category with grand totals", () => {
    const a = slab();
    a.id = "a"; a.layer = "Walls"; a.name = "A";
    const b = makeBox(2, 2, 2, { x: 0, y: 0, z: 1 });
    b.id = "b"; b.layer = "Structure"; b.name = "B";
    const summary = computeQuantityTakeoff([a, b], {
      a: wallProps(),
      b: wallProps({ category: "Column", level: "L2", mark: "C-1", materialId: "timber" }),
    }, "m");
    expect(summary.objectCount).toBe(2);
    expect(summary.byLayer.map((g) => g.key)).toEqual(["Structure", "Walls"]);
    expect(summary.byCategory.map((g) => g.key)).toEqual(["Column", "Wall"]);
    expect(summary.byCategory[0]?.count).toBe(1);
    expect(summary.grandTotal.count).toBe(2);
    expect(summary.grandTotal.volume).toBeCloseTo(208, 9);
    expect(summary.grandTotal.footprintArea).toBeCloseTo(104, 9);
    expect(summary.totalVolume).toBeCloseTo(summary.grandTotal.volume!, 9);
    expect(summary.totals).toBe(summary.grandTotal);
  });

  it("converts quantities to millimetres when units are mm", () => {
    const mesh = makeBox(2, 2, 2, { x: 0, y: 0, z: 1 });
    mesh.id = "mm1";
    const summary = computeQuantityTakeoff([mesh], {}, "mm");
    const row = summary.rows[0] as (typeof summary.rows)[number];
    expect(row.width).toBeCloseTo(2000, 6);
    expect(row.footprintArea).toBeCloseTo(4e6, 3);
    expect(row.volume).toBeCloseTo(8e9, 0);
  });

  it("handles an empty document", () => {
    const summary = computeQuantityTakeoff([], {}, "m");
    expect(summary.rows).toHaveLength(0);
    expect(summary.grandTotal.count).toBe(0);
    expect(summary.grandTotal.volume).toBe(0);
    const csv = formatTakeoffCsv(summary);
    expect(csv).toContain("Grand Total");
    expect(csv.split("\r\n")[0]).toContain("Name");
  });

  it("formats a header and one detail row per object", () => {
    const mesh = slab();
    mesh.id = "h1"; mesh.name = "Slab A"; mesh.layer = "Walls";
    const summary = computeQuantityTakeoff([mesh], { h1: wallProps() }, "m");
    const csv = formatTakeoffCsv(summary);
    const lines = csv.split("\r\n");
    expect(lines[0]).toBe(
      "Name,Layer,Category,Level,Mark,Material,Triangles,Vertices,Width,Depth,Height,Base Elevation,Footprint Area,Surface Area,Volume",
    );
    expect(lines[1]).toContain("Slab A,Walls,Wall,L1,W-101,concrete,12");
  });

  it("quotes fields containing commas and doubles embedded quotes (RFC 4180)", () => {
    const mesh = slab();
    mesh.id = "q1";
    mesh.name = 'Wall, "A"';
    const summary = computeQuantityTakeoff([mesh], {}, "m");
    const csv = formatTakeoffCsv(summary);
    expect(csv).toContain('"Wall, ""A"""');
  });

  it("quotes fields containing newlines", () => {
    const mesh = slab();
    mesh.id = "q2";
    mesh.name = "Line1\nLine2";
    const summary = computeQuantityTakeoff([mesh], {}, "m");
    const csv = formatTakeoffCsv(summary);
    expect(csv).toContain('"Line1\nLine2"');
  });

  it("emits Summary by Layer, Summary by Category and a final Grand Total row", () => {
    const mesh = slab();
    mesh.id = "g1"; mesh.name = "Slab A"; mesh.layer = "Walls";
    const summary = computeQuantityTakeoff([mesh], { g1: wallProps() }, "m");
    const csv = formatTakeoffCsv(summary);
    expect(csv).toContain("Summary by Layer");
    expect(csv).toContain("Summary by Category");
    const lines = csv.split("\r\n");
    const last = lines[lines.length - 1] as string;
    expect(last.startsWith("Grand Total,")).toBe(true);
    expect(last).toContain(",100");
  });

  it("exposes a download helper that is a no-op without a DOM", () => {
    expect(typeof downloadTakeoffCsv).toBe("function");
    expect(downloadTakeoffCsv.length).toBeGreaterThanOrEqual(1);
    const summary = computeQuantityTakeoff([], {}, "m");
    expect(() => downloadTakeoffCsv(summary)).not.toThrow();
    expect(() => downloadTakeoffCsv(summary, "takeoff")).not.toThrow();
  });
});
