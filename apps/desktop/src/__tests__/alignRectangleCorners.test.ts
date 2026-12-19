import { expect, it } from "vitest";
import { buildCatalog } from "../core/blueprint/catalog";
import { ALIGN_REFUSAL, alignRectangleCorners, mismatchedRectangleOrder } from "../core/blueprint/loftCornerHint";
import type { CurveData } from "../types/blueprint";

import { persistedCurveGraph } from "./fixtures/curveBlueprintContracts";

const square = (z: number): CurveData => ({
  kind: "Polyline", closed: true,
  points: [[-2,-1],[2,-1],[2,1],[-2,1]].map(([x,y]) => ({ x, y, z })),
});

it("matches cyclic and reversed starts without changing either source", () => {
  for (let i = 0; i < 4; ++i) for (const step of [1, -1]) {
    const a = square(7), b = square(11);
    b.points = b.points.map((_, j) => b.points[(i + j * step + 4) % 4]);
    const pair = [a, b], before = JSON.stringify(pair);
    expect(alignRectangleCorners(pair)).toEqual([a, square(11)]);
    expect(JSON.stringify(pair)).toBe(before);
  }
});

it("defaults off in the graph and the helper rejects unsupported corner matches", () => {
  const pin=buildCatalog().find(s=>s.kind==="solid.loft_sections")!.inputs.find(p=>p.id==="align_corners")!;
  expect(pin.default_value).toEqual({kind:"Bool",value:false});
  const graph=persistedCurveGraph("legacyAlign");
  expect(graph.nodes[0].params.align_corners).toEqual({kind:"Bool",value:true});
  expect(alignRectangleCorners([square(7),square(11),square(13)])).toBeNull();
  expect(alignRectangleCorners([square(7),square(7)])).toBeNull();
  const altered=square(11);altered.points[1].x+=1;
  expect(alignRectangleCorners([square(7),altered])).toBeNull();
  const rotated=square(11);rotated.points.push(rotated.points.shift()!);
  expect(mismatchedRectangleOrder([square(7),rotated])).toBe(true);
  expect(ALIGN_REFUSAL).toMatch(/Smooth off/);
});
