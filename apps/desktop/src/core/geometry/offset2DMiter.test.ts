import { expect, it } from "vitest";
import { offset2DMiterCurve, signedArea2 } from "./offset2DMiter";
import { toVec3, type Pt } from "./math";

it("keeps positive offsets outward for a small CCW footprint at survey coordinates", () => {
  const x = 40_000_000, y = 5_000_000;
  const ring: Pt[] = [[x,y,0],[x+0.125,y,0],[x+0.125,y+0.125,0],[x,y+0.125,0]];
  const result = offset2DMiterCurve({
    id: "post", name: "post", layer: "site", color: [1,2,3],
    kind: "Polyline", closed: true, points: ring.map(toVec3),
  }, 0.025, 4);
  expect(result.points[0]?.x).toBeCloseTo(x - 0.025, 6);
  expect(signedArea2(ring.map(([a,b]) => [a,b]))).toBe(0.015625);
});
