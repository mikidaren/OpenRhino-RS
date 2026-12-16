import { expect, it } from "vitest";
import type { CurveData, Vec3 } from "../../types/blueprint";
import { formatMeasurement } from "../../core/measurement";
import { readPreselectedCircleDiameter } from "./preselectedCircleDiameter";

const create = (points: Vec3[], overrides: Partial<CurveData> = {}): CurveData => ({
  id: "target", name: "Circle", kind: "Circle", closed: true, points, ...overrides,
});
const loop = (n: number, radius: number, sweep = 2 * Math.PI): Vec3[] =>
  Array.from({ length: n }, (_, i) => ({
    x: radius * Math.cos(sweep * i / n),
    y: radius * Math.sin(sweep * i / n), z: 0,
  }));
const read = (curve: CurveData) => readPreselectedCircleDiameter(["target"], false, () => [curve]);

it("reports the sampled diameter of a true 4 mm circle in linear document units", () => {
  const points = loop(64, .002);
  const answer = read(create(points));
  expect(answer.kind).toBe("measured");
  if (answer.kind !== "measured") throw Error("Expected a fit.");
  expect(answer.metres).toBeCloseTo(.004, 14);
  expect(formatMeasurement(answer.metres, 1, "mm")).toBe("4 mm");
  expect(formatMeasurement(answer.metres, 1, "ft")).toBe("0.0131233595801 ft");
});

it("accepts a full tilted loop in either order with an optional repeated terminal point", () => {
  const points = loop(16, 2).map(({ x, y }) => ({ x: x + 4, y: y * .6 - 8, z: y * .8 + 1 })).reverse();
  const answer = read(create([...points, points[0]!]));
  expect(answer.kind).toBe("measured");
  if (answer.kind !== "measured") throw Error("Expected a fit.");
  expect(answer.metres).toBeCloseTo(4, 12);
});

it("refuses ellipse samples, falsely closed arcs, stars, duplicates and mesh/stale fallback", () => {
  const points = loop(5, 2);
  const lifted = points.map((p, i) => i === 1 ? { ...p, z: 1 } : p);
  for (const curve of [
    create(points.map(p => ({ ...p, y: p.y * 1.5 }))),
    create(loop(24, 2, Math.PI)),
    create([points[0]!, points[2]!, points[4]!, points[1]!, points[3]!]),
    create([points[0]!, ...points]),
    create(lifted),
    create(points, { closed: false }),
    create(points, { kind: "Polygon" }),
  ]) expect(read(curve)).toEqual({ kind: "unsupported" });
  const noProbe = () => { throw Error("No target must not query geometry."); };
  expect(readPreselectedCircleDiameter([], false, noProbe)).toEqual({ kind: "preselect" });
  expect(readPreselectedCircleDiameter(["target"], true, noProbe)).toEqual({ kind: "preselect" });
  expect(readPreselectedCircleDiameter(["target"], false, () => [])).toEqual({ kind: "unavailable" });
  expect(readPreselectedCircleDiameter(["stale"], false, () => [create(points)])).toEqual({ kind: "unavailable" });
});
