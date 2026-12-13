import { it, expect } from "vitest";
import { rectangleLoftRing } from "../core/blueprint/rectangleLoftRing";
import type { CurveData } from "../types/blueprint";

const rect: CurveData = {
  kind: "Rectangle", closed: true,
  points: [[-2,-1],[2,-1],[2,1],[-2,1]].map(([x,y]) => ({x, y, z: 7})),
};

it.each([5, 31, 32])("keeps each corner and signed area at %i samples", n => {
  const original = JSON.stringify(rect);
  for (const reversed of [false, true]) {
    const points = reversed ? [...rect.points].reverse() : rect.points;
    const ring = rectangleLoftRing({ ...rect, points }, points, n)!;
    expect(ring).toHaveLength(n);
    expect(ring[0]).toEqual(points[0]);
    for (const p of points) expect(ring).toContainEqual(p);
    const twiceArea = ring.reduce((sum, p, i) => {
      const q = ring[(i + 1) % n];
      return sum + p.x * q.y - p.y * q.x;
    }, 0);
    expect(twiceArea / 2).toBeCloseTo(reversed ? -8 : 8, 12);
    expect(ring.every(p => p.z === 7)).toBe(true);
  }
  expect(JSON.stringify(rect)).toBe(original);
});

it("does not reinterpret a polyline, open ring, crossing or collapsed rectangle", () => {
  const p = rect.points;
  expect(rectangleLoftRing({ ...rect, kind: "Polyline" }, p, 32)).toBeNull();
  expect(rectangleLoftRing({ ...rect, closed: false }, p, 32)).toBeNull();
  expect(rectangleLoftRing(rect, [p[0],p[2],p[1],p[3]], 32)).toBeNull();
  expect(rectangleLoftRing(rect, [p[0],p[0],p[2],p[3]], 32)).toBeNull();
});
