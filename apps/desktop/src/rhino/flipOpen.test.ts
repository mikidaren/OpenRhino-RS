import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { findCommandSpec } from "./commands";
import { executeGapFillR610Command as run, type GapFillR610Ctx } from "./gapFillR610";

const curve: CurveData = {
  id: "c", kind: "Polyline", closed: false, name: "Section", layer: "Front", color: [11,22,33],
  points: [{x:2,y:0,z:5}, {x:4,y:0,z:7}, {x:8,y:0,z:6}],
};

function edit(source: CurveData, ctx: GapFillR610Ctx = {}) {
  const changes: CurveData[] = [];
  expect(run("flip", "", { curves: [source], selectedCurveIds: ["c"], ...ctx,
    updateCurve: cv => changes.push(cv) })).toBe(true);
  return changes;
}

it("reverses explicit XYZ point order once, with all object properties intact", () => {
  for (const alias of ["Flip", "FlipCrv", "Reverse"]) expect(findCommandSpec(alias)?.name).toBe("Flip");
  const line: CurveData = { ...curve, kind:"Line", points:curve.points.slice(0,2) };
  for (const source of [curve,line]) {
    const before = JSON.stringify(source);
    const changes = edit(source);
    expect(JSON.stringify(source)).toBe(before);
    expect(changes).toEqual([{ ...source, points: source.points.slice().reverse() }]);
    expect(edit(changes[0])).toEqual([source]);
  }
});

it("does not choose the last curve, reverse a seam, or modify linked/locked data", () => {
  const rejected: GapFillR610Ctx[] = [
    { selectedCurveIds: [] }, { selectedCurveIds:["c","other"] }, { selectedMeshIds:["m"] },
    { hiddenCurveIds:["c"] }, { lockedCurveIds:["c"] }, { curves:[curve,curve] },
    { historyLinks:{ c:"parent" } }, { historyLinks:{ child:"c" } },
  ];
  for (const ctx of rejected) expect(edit(curve,ctx)).toEqual([]);
  expect(edit({ ...curve, closed:true })).toEqual([]);
  expect(edit({ ...curve, points:[...curve.points,curve.points[0]] })).toEqual([]);
  expect(edit({ ...curve, kind:"Arc" })).toEqual([]);
  const seam = { ...curve, seam:1 };
  expect(edit(seam)).toEqual([]);
});
