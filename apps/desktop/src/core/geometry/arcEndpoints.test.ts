import { expect, it } from "vitest";
import { arcThrough3Points } from "./gapFillR67";
import type { Pt } from "./math";

it("preserves both exact connection points of a fillet at survey coordinates", () => {
  const start: Pt = [40000000, 5000000, 0];
  const end: Pt = [40000001, 5000002, 0];
  const arc = arcThrough3Points(start, [40000000.5, 5000001, 0.4], end);
  expect(arc).toHaveLength(26);
  expect([arc[0], arc[25]]).toEqual([start, end]);
});
