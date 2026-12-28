import { expect, it } from "vitest";
import { measure } from "./calibration";

it("recovers the same physical size from a horizontal, vertical or diagonal reference on a 2:1 image", () => {
  for (const [end, distance] of [
    [[0.5, 0], 1],
    [[0, 1], 1],
    [[0.5, 1], Math.SQRT2],
  ] as const) {
    const size = measure({ start: [0, 0], end: [...end], distance }, 2)!;
    expect(size.width).toBeCloseTo(2);
    expect(size.height).toBeCloseTo(1);
  }
});
it("retains the picked direction and origin for portrait sources", () => {
  const size = measure({ start: [0.75, 0.75], end: [0.25, 0.5], distance: Math.SQRT2 }, 0.5)!;
  expect(size.angle).toBeCloseTo((-3 * Math.PI) / 4);
  expect(size.height).toBeCloseTo(4);
});
it("requires a nonzero image span and a positive physical distance", () => {
  expect(measure({ start: [0, 0], end: [0, 0], distance: 1 }, 1)).toBeUndefined();
  expect(measure({ start: [0, 0], end: [1, 1], distance: 0 }, 1)).toBeUndefined();
});
