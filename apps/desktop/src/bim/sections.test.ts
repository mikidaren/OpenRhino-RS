import { expect, it } from "vitest";
import { clipBody, cutHeight } from "./sections";
import { schedule } from "./schedule";
import type { Item, Level } from "./index";
import type { KernelRenderCacheV2 } from "../app/kernelReadProjectionV2";
const cache = {
  bodyId: "test",
  placement: {
    origin: { x: 0, y: 0, z: -1 },
    x_axis: { x: 0, y: 0, z: 1 },
    y_axis: { x: 0, y: 1, z: 0 },
    normal: { x: -1, y: 0, z: 0 },
  },
  positions: [
    [0, 0, 0],
    [2, 0, 0],
    [0, 2, 0],
  ],
  indices: [0, 1, 2],
  normals: [
    [0, 0, 1],
    [0, 0, 1],
    [0, 0, 1],
  ],
  edges: [
    [0, 0, 0],
    [2, 0, 0],
  ],
  edgeSegmentIds: ["E"],
  triangleFaceIds: ["F"],
  planarSheet: true,
} as unknown as KernelRenderCacheV2;
it("clips the render copy against world Z, keeps source identities and leaves the read projection intact", () => {
  const c = clipBody(cache, 0)!;
  expect(c.triangleFaceIds).toEqual(["F", "F"]);
  expect(c.indices.length).toBe(6);
  expect(c.positions.every((p) => p[0] <= 1)).toBe(true);
  expect(c.edges[1]).toEqual([1, 0, 0]);
  expect(clipBody(cache, -2)).toBeUndefined();
  expect(clipBody(cache, 2)).toBe(cache);
  expect(cache.indices).toHaveLength(3);
});
it("uses ascending elevations and measures sheets without inventing volume", () => {
  const item = { cache } as Item;
  const items = [item];
  const level = {
    key: "b",
    name: "B1",
    elevation: -3,
    items,
    groups: new Map([["Slab", items]]),
  } as Level;
  expect(cutHeight([level, { ...level, elevation: 1 }], level)).toBe(0);
  expect(schedule([level])[0].values).toMatchObject({
    count: 1,
    areaM2: 2,
    volumeM3: null,
    minZM: -1,
    maxZM: 1,
  });
});
