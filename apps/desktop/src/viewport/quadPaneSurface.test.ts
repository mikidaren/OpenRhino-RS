import { it, expect } from "vitest";
import { FOUR_PRESETS } from "./constants";
import { setQuadPaneSurface } from "./quadPaneSurface";

it.each([1, 0.75, 1.1, 1.25, 1.3, 1.5, 2.5])("tiles and restores every drawing-buffer pixel at DPR %s", ratio => {
  // Includes an odd backing size after Three's fractional render-scale truncation.
  const width = Math.floor(1171 * ratio), height = Math.floor(559 * ratio);
  const view: number[][] = [], scissors: number[][] = [];
  for (const preset of FOUR_PRESETS) setQuadPaneSurface({
    domElement: { width, height }, getPixelRatio: () => ratio,
    setViewport(x, y, w, h) { view.push([x, y, w, h]); },
    setScissor(x, y, w, h) { scissors.push([x, y, w, h]); },
  }, preset);
  expect(view).toEqual(scissors);
  const physical = view.map(rect => rect.map(n => Math.floor(n * ratio)));
  expect(physical).toEqual(view.map(rect => rect.map(n => Math.round(n * ratio))));
  const [top, perspective, front, right] = physical;
  expect(front.slice(0,2)).toEqual([0,0]);
  expect(right.slice(0,2)).toEqual([front[2],0]);
  expect(top.slice(0,2)).toEqual([0,front[3]]);
  expect(perspective.slice(0,2)).toEqual([front[2],front[3]]);
  expect(top[2]).toBe(front[2]); expect(perspective[2]).toBe(right[2]);
  expect(top[3]).toBe(perspective[3]); expect(front[3]).toBe(right[3]);
  expect(physical.reduce((sum,[,,w,h]) => sum+w*h,0)).toBe(width*height);
  expect(perspective[0]+perspective[2]).toBe(width); expect(perspective[1]+perspective[3]).toBe(height);
});
