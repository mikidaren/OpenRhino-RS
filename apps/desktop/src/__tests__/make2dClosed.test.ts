import { expect, it } from "vitest";
import { computeMake2D } from "../viewport/drafting";

const corners = [[0,0], [5,0], [5,3], [0,3]].map(([x,y]) => ({ x, y, z: 2 }));

it.each([true, false])("Make2D closes a rectangle exactly once (explicit endpoint: %s)", (repeat) => {
  const points = repeat ? [...corners, corners[0]] : corners;
  const out = computeMake2D([], [{ name: "outline", kind: "Polyline", points, closed: true }], "top", false);
  expect(out.visibleCount).toBe(4);
  expect(out.dxf.match(/\nLINE\n/g)).toHaveLength(4);
  expect(out.curves[0].closed).toBe(true);
  expect(out.curves[0].points).toHaveLength(4);
});

it("Make2D leaves the same open polyline open", () => {
  const out = computeMake2D([], [{ name: "open", kind: "Polyline", points: corners, closed: false }], "top", false);
  expect(out.visibleCount).toBe(3);
  expect(out.curves[0].closed).toBe(false);
});
