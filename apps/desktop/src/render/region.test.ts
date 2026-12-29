import { expect, it } from "vitest";
import { bevelTiles } from "../materials/bevel";
import { exposure, regionPixels } from "./Region";

it("rounds a shared crease, leaving smooth seams, UV and source geometry alone", () => {
  const v = new Float32Array(72);
  for (const [i, p] of [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 0, 0],
    [0, 0, 0],
    [0, 0, -1],
  ].entries()) {
    v.set(p, i * 12);
    v[i * 12 + (i < 3 ? 5 : 4)] = 1;
  }
  const src = v.slice(),
    tiles = new Float32Array(26);
  tiles[0] = 1;
  expect(bevelTiles(v, tiles, 6, 0, 1, [])).toBe(tiles);
  const out = bevelTiles(v, tiles, 6, 0, 0.001, [3]);
  expect([out[7], out[8], out[20]]).toEqual([-4, 3, 0]);
  expect(v).toEqual(src);
  for (let i = 3; i < 6; i++) v.set([0, 0, 1], i * 12 + 3);
  expect(bevelTiles(v, tiles, 6, 3, 1, [])).toEqual(tiles);
});
it("covers the selected extent on odd images and meters once", () => {
  expect(regionPixels({ x: 0.5, y: 0.5, w: 0.5, h: 0.5 }, 101, 99)).toEqual({ x: 50, y: 49, w: 51, h: 50 });
  expect(exposure(new Uint8ClampedArray([20, 20, 20, 255]), 0)).toBe(3);
  expect(exposure(new Uint8ClampedArray([255, 255, 255, 255]), 0)).toBeLessThan(0);
});
