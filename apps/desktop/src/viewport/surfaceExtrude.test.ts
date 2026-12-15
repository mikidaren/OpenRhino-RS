import {expect, it} from "vitest";
import {surfaceExtrudeAxisMask, type SurfaceExtrudeAxis} from "./surfaceExtrude";

const world: SurfaceExtrudeAxis[] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

it("supports only the transverse axis for an XZ or YZ plane", () => {
  expect(surfaceExtrudeAxisMask([0, 1, 0], world)).toBe(2);
  expect(surfaceExtrudeAxisMask([-1, 0, 0], world)).toBe(1);
});

it("keeps every non-tangent axis for oblique surfaces, regardless of winding", () => {
  expect(surfaceExtrudeAxisMask([1, 1, 1], world)).toBe(7);
  expect(surfaceExtrudeAxisMask([-1, -1, -1], world)).toBe(7);
});

it("evaluates the actual gizmo frame, skipping degenerate normals and noise on tangent axes", () => {
  const turned: SurfaceExtrudeAxis[] = [[0, 1, 0], [-1, 0, 0], [0, 0, 1]];
  expect(surfaceExtrudeAxisMask([2e-15, 9, 0], turned)).toBe(1);
  expect(surfaceExtrudeAxisMask([0, 0, 0], world)).toBe(0);
  expect(surfaceExtrudeAxisMask([Infinity, 1, 0], world)).toBe(0);
});
