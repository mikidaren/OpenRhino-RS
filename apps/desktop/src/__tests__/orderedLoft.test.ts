import { describe, expect, it } from "vitest";
import { loftCurvesLocal } from "../app/sceneHelpers";
import type { CurveData } from "../types/blueprint";

const profile = (y: number, coordinates = [0, 3, 6]): CurveData => ({
  kind: "Polyline", closed: false,
  points: coordinates.map((x) => ({ x, y, z: 0 })),
});
const square = (z: number): CurveData => ({
  kind: "Polyline", closed: true,
  points: [[0, 0], [4, 0], [4, 4], [0, 4], [0, 0]].map(([x, y]) => ({ x, y, z })),
});

describe("interactive loft through ordered sections", () => {
  it("uses all three sections in selection order and retains equal-count correspondence", () => {
    const middle = profile(3, [0, 1, 7]);
    const later = profile(8, [0, 2, 6]);
    const mesh = loftCurvesLocal([profile(0), middle, later]);
    expect(mesh.positions).toHaveLength(9);
    expect(mesh.positions.slice(3, 6)).toEqual([[0, 3, 0], [1, 3, 0], [7, 3, 0]]);
    expect(mesh.indices).toHaveLength(24);
    expect(mesh.indices.some((i) => i >= 6)).toBe(true);
    expect(mesh.normals.every((v) => Math.abs(Math.hypot(...v) - 1) < 1e-8)).toBe(true);
    expect(loftCurvesLocal([profile(0), later, middle]).positions.slice(3, 6))
      .toEqual([[0, 8, 0], [2, 8, 0], [6, 8, 0]]);
  });

  it("preserves mismatched arc-length knots and aligns an opposed open profile", () => {
    const first = profile(0, [0, 1, 6]);
    const second = profile(2, [6, 5, 2, 0]);
    const mesh = loftCurvesLocal(first, second);
    const expected = [0, 1, 2, 5, 6];
    expect(mesh.positions.slice(0, 5).map((v) => v[0])).toEqual(expected);
    expect(mesh.positions.slice(5).map((v) => v[0])).toEqual(expected);
    expect(second.points.map((p) => p.x)).toEqual([6, 5, 2, 0]);
  });

  it("closes the spans of closed rings without duplicating each seam", () => {
    const mesh = loftCurvesLocal([square(0), square(2), square(5)]);
    expect(mesh.positions).toHaveLength(12);
    expect(mesh.indices).toHaveLength(48);
    expect(mesh.indices).toContain(11);
  });

  it("rejects single, mixed or degenerate profiles without a fake mesh", () => {
    expect(loftCurvesLocal([profile(0)]).indices).toEqual([]);
    expect(loftCurvesLocal([profile(0), square(2)]).positions).toEqual([]);
    expect(loftCurvesLocal([profile(0), profile(2, [1, 1])]).indices).toEqual([]);
    expect(loftCurvesLocal([profile(0), profile(0)]).positions).toEqual([]);
  });
});
