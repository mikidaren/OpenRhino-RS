import { expect, it } from "vitest";
import { applyInteractiveTextInput, startInteractiveSession } from "./interactive";
import { WORLD_FRONT_CPLANE } from "../viewport/cplane";

const at = [0, 0, 0] as [number, number, number];
const apply = (s: ReturnType<typeof startInteractiveSession>, raw: string, units: "m" | "mm" = "mm") =>
  applyInteractiveTextInput(s, raw, at, "Default", [], units);

it("keeps bare world-metre tuples and converts mixed or explicit tuple components independently", () => {
  const start = startInteractiveSession("Rotate3D", {}, ["body"]);
  expect(apply(start, "1, 2, -3").session?.pickedPoints).toEqual([[1, 2, -3]]);
  const a = apply(start, "1000mm, 2000, -3000").session!;
  expect(a.pickedPoints).toEqual([[1, 2, -3]]);
  const b = apply(a, "@0 m, 0cm, 1000mm").session!;
  expect(b.pickedPoints).toEqual([[1, 2, -3], [1, 2, -2]]);
  expect(apply(b, "90deg").transformAction).toMatchObject({ pivot: [1, 2, -3], rotateAxis: [0, 0, 1], rotateDegZ: 90 });
});

it("keeps explicit world points independent of the active construction plane", () => {
  const start = startInteractiveSession("Rotate3D", {}, ["body"]);
  start.viewportPointFrame = { plane: WORLD_FRONT_CPLANE, preset: "front" };
  const a = apply(start, "w1m, -200cm, 3").session!;
  expect(a.pickedPoints).toEqual([[1, -2, 0.003]]);
  const b = apply(a, "0m 1 m 2e3 mm").session!;
  expect(b.pickedPoints).toEqual([[1, -2, 0.003], [0, 1, 2]]);
});

it("uses numeric tuples as Move points and preserves scalar Move dimensions", () => {
  const start = startInteractiveSession("Move", {}, ["body"]);
  const a = apply(start, "1m,0cm,0in").session!;
  expect(apply(a, "@600mm,0,0").transformAction?.translate).toEqual([0.6000000000000001, 0, 0]);
  expect(apply(a, "600mm").transformAction?.translate?.[0]).toBeCloseTo(-0.6, 13);
});

it.each(["1m,,2m", "1m,2m,3m,4m", "1m,2deg,3m", "@1m,2m,1e999m"])("does not consume malformed tuple %s as a point", input => {
  const start = startInteractiveSession("Rotate3D", {}, ["body"]);
  expect(apply(start, input).session?.pickedPoints).toEqual([]);
});
