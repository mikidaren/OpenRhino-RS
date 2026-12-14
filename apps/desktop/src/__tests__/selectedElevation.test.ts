import { expect, it } from "vitest";
import { meshElevation, selectionElevation } from "../ai/selectedElevation";

const positions: [number, number, number][] = [[0,0,-3],[1,0,8.25],[0,1,0],[0,0,99]];

it("reads indexed world bounds without modifying the mesh", () => {
  const mesh = { positions, indices: [0,1,2] };
  const before = structuredClone(mesh);
  expect(meshElevation(mesh)).toEqual({ bottom: -3, top: 8.25, height: 11.25 });
  expect(mesh).toEqual(before);
});

it("rejects malformed triangles and non-finite points", () => {
  for (const indices of [[], [0,1], [0,1,4], [0,1,1.5]]) {
    expect(meshElevation({ positions, indices })).toBeNull();
  }
  expect(meshElevation({ positions: [...positions, [0,0,NaN]], indices: [0,1,4] })).toBeNull();
});

it("reports the overall span across gaps, never a subtotal for invalid selections", () => {
  const lower = { positions, indices: [0,1,2] };
  const upper = { positions, indices: [1,2,3] };
  expect(selectionElevation([lower, upper])).toEqual({ bottom: -3, top: 99, height: 102, count: 2 });
  expect(selectionElevation([lower, { positions, indices: [] }])).toBeNull();
  expect(selectionElevation(Array(33).fill(lower))).toBeNull();
  expect(selectionElevation([])).toBeNull();
});
