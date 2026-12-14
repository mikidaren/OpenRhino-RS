import { expect, it } from "vitest";
import { cplaneFromPoints, cplaneZAxis } from "./cplane";

it("rejects collinear survey guides even when their raw cross product rounds away from zero", () => {
  expect(cplaneFromPoints([0, 0, 0], [1553.1, 1553.3, 0], [4659.3, 4659.9, 0])).toBeNull();
});

it("retains the plane orientation for a 1 mm departure from the survey line", () => {
  const cp = cplaneFromPoints([0, 0, 0], [1553.1, 1553.3, 0], [4659.3, 4659.901, 0]);
  expect(cp && cplaneZAxis(cp)[2]).toBeCloseTo(1);
});
