import { describe, expect, it } from "vitest";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { buildSnapCandidates, type SnapCandidate } from "./osnap";

type Point = SnapCandidate["point"];
const mesh = (id: string, positions: Point[], edges: Point[] = [], indices: number[] = []): TriMeshData => ({
  id, name: id, layer: "Default", color: [1, 1, 1], positions, normals: [], edges, indices,
});
const curve = (id: string, kind: CurveData["kind"], points: Point[], closed = false): CurveData => ({
  id, kind, closed, points: points.map(([x, y, z]) => ({ x, y, z })),
});
const rows = (kind: SnapCandidate["kind"], points: Point[]): SnapCandidate[] => points.map(point => ({ kind, point }));
const ofKind = (candidates: SnapCandidate[], kind: SnapCandidate["kind"]) => candidates.filter(row => row.kind === kind).map(row => row.point);

describe("exact snap-candidate deduplication", () => {
  it("retains the first source's actual coordinates separately for each kind and emits the original kind order", () => {
    const a: Point = [-0, 0, 0], b: Point = [1, 2, 3], zero: Point = [0, -0, -0], end: Point = [2, 4, 6];
    const meshes = [mesh("a", [a, b], [a, b, b, a]), mesh("b", [zero, b], [], [0, 1, 0]), mesh("hidden", [[99, 99, 99]])];
    const curves = [curve("poly", "Polyline", [zero, b, end]), curve("hidden-curve", "Line", [[80, 0, 0], [81, 0, 0]])];
    const candidates = buildSnapCandidates(meshes, curves, new Set(["hidden"]), new Set(["hidden-curve"]), { subdControlPoints: { b: [zero, [9, 9, 9]] } });
    // Expected order is the previous string-set implementation's public order,
    // including an End from the curve but Vertex from the first mesh at zero.
    expect(candidates).toStrictEqual([
      ...rows("End", [zero, end, b]),
      ...rows("Point", [zero, b, end]),
      ...rows("Mid", [[0.5, 1, 1.5], [1.5, 3, 4.5], [0, -0, -0]]),
      ...rows("Cen", [[0.5, 1, 1.5]]),
      ...rows("Quad", [[1, 1, 1.5], [-0, 1, 1.5], [0.5, 2, 1.5], [0.5, 0, 1.5], [0.5, 1, 3], [0.5, 1, 0]]),
      ...rows("Node", [b]),
      ...rows("Vertex", [a, b, [9, 9, 9]]),
    ]);
    expect(Object.is(ofKind(candidates, "End")[0][0], 0)).toBe(true);
    expect(Object.is(ofKind(candidates, "Vertex")[0][0], -0)).toBe(true);
  });

  it("matches the old finite coordinate-string identity at signed zero and non-round values", () => {
    const points: Point[] = [
      [-0, 0, -0], [0, -0, 0], [1, 2, 3], [1 + Number.EPSILON, 2, 3],
      [Number.MIN_VALUE, 0, 0], [-Number.MIN_VALUE, 0, 0],
      [1e-300, 1e20, -2.5], [1e-300, 1e20, -2.5], [1e-300, 1e20, -2.5000000000000004],
      [1e100, -1e100, 1e-20], [Infinity, 0, 0], [0, NaN, 0], [0, 0, -Infinity],
    ];
    const seen = new Set<string>();
    const expected = points.filter(p => {
      const key = `${p[0]},${p[1]},${p[2]}`;
      if (!p.every(Number.isFinite) || seen.has(key)) return false;
      seen.add(key); return true;
    });
    const candidates = buildSnapCandidates([mesh("samples", points)], [], new Set());
    expect(ofKind(candidates, "End")).toStrictEqual(expected);
    expect(ofKind(candidates, "Vertex")).toStrictEqual(expected);
    expect(candidates.every(row => row.point.every(Number.isFinite))).toBe(true);
  });

  it("preserves each sampled circle/arc's existing End, Point, Quad and Node rules", () => {
    const circle = curve("circle", "Circle", [[1, 0, 0], [0, 1, 0], [-1, 0, 0], [0, -1, 0]], true);
    const arc = curve("arc", "Arc", [[1, 0, 0], [0, 1, 0], [-1, 0, 0]]);
    const candidates = buildSnapCandidates([], [circle, arc], new Set());
    expect(ofKind(candidates, "End")).toStrictEqual([[1, 0, 0], [-1, 0, 0]]);
    expect(ofKind(candidates, "Point")).toStrictEqual([[1, 0, 0], [0, 1, 0], [-1, 0, 0], [0, -1, 0]]);
    expect(ofKind(candidates, "Node")).toStrictEqual([]);
    expect(ofKind(candidates, "Quad")).toStrictEqual([[-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0]]);
    expect(ofKind(candidates, "Cen").every(p => Math.hypot(...p) < 1e-12)).toBe(true);
    expect(ofKind(candidates, "Cen").length).toBeGreaterThan(0);
  });

  it("does not retain previous candidates across hidden-layer and reordered rebuilds", () => {
    const a = mesh("a", [[-0, 0, 0], [2, 0, 0]], [[-0, 0, 0], [2, 0, 0]]);
    const b = mesh("b", [[0, -0, 0], [2, 0, 0]], [[0, -0, 0], [2, 0, 0]]);
    expect(ofKind(buildSnapCandidates([a, b], [], new Set()), "End")[0]).toStrictEqual([-0, 0, 0]);
    expect(ofKind(buildSnapCandidates([b, a], [], new Set()), "End")[0]).toStrictEqual([0, -0, 0]);
    expect(ofKind(buildSnapCandidates([a, b], [], new Set(["a"])), "End")[0]).toStrictEqual([0, -0, 0]);
    expect(buildSnapCandidates([a, b], [], new Set(["a", "b"]))).toEqual([]);
  });
});
