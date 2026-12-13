import { expect, it } from "vitest";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import { buildCatalog } from "../core/blueprint/catalog";
import { ALIGN_REFUSAL, alignRectangleCorners } from "../core/blueprint/loftCornerHint";
import type { BlueprintGraph, CurveData, PinValue } from "../types/blueprint";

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

it("defaults off, and refuses unsupported opt-ins instead of falling back", () => {
  const pin = buildCatalog().find(s => s.kind === "solid.loft_sections")!.inputs.find(p => p.id === "align_corners")!;
  expect(pin.default_value).toEqual({kind:"Bool",value:false});
  const curve = (z: number): PinValue => ({kind:"Curve",value:square(z)});
  const yes: PinValue = {kind:"Bool",value:true};
  const run = (params: Record<string,PinValue>) => {
    const g: BlueprintGraph = {name:"Loft",version:"1.0",description:"",wires:[],
      nodes:[{id:"L",kind:"solid.loft_sections",position:[0,0],params}]};
    return evaluateGraphLocal(g);
  };
  const input = { a:curve(7), b:curve(11) };
  expect(run(input).meshes.length).toBe(1);
  expect(run({...input,align_corners:yes}).meshes.length).toBe(1);
  for (const extra of [{smooth:yes},{c:curve(13)},{b:curve(7)}] as Record<string,PinValue>[]) {
    const out = run({...input,align_corners:yes,...extra});
    expect(out.meshes).toHaveLength(0);
    expect(out.diagnostics[0]?.message).toBe(ALIGN_REFUSAL);
  }
});
