import { expect, it } from "vitest";
import type { CurveData, Vec3 } from "../../types/blueprint";
import { filletPickedLines } from "./filletPickedLines";
import { dotPt, lengthPt, subPt, toPt } from "./math";

const p = (x: number, y: number, z = 8) => ({x,y,z});
const line = (id: string, a: Vec3, b: Vec3): CurveData =>
  ({id, name: id, layer: "A-Wall", kind: "Line", closed: false, points: [a,b]});
const a = line("a",p(-6,0),p(6,0)), b = line("b",p(0,4),p(0,-4));

it.each([[1,1],[-1,1],[1,-1],[-1,-1]] as [number,number][])("side (%i,%i) controls retained endpoints independently of line order", (x,y) => {
  const before = structuredClone([a,b]);
  const r = filletPickedLines(a,b,p(x*3,0),p(0,y*2),1.5);
  if (!r.ok) throw Error(r.error);
  expect(r.keep).toEqual([x>0?1:0,y>0?0:1]);
  expect(r.center.x).toBeCloseTo(1.5*x,12);
  expect(r.center.y).toBeCloseTo(1.5*y,12);
  expect(r.arc.id).toBeUndefined();
  for (const i of [0,1] as const) {
    const keep = r.keep[i], original = before[i]!;
    expect(r.lines[i].id).toBe(original.id);
    expect(r.lines[i].layer).toBe(original.layer);
    expect(r.lines[i].points[keep]).toEqual(original.points[keep]);
    expect(r.lines[i].points[1-keep]).toEqual(r.tangencies[i]);
    expect(r.lines[i].points[1-keep]).not.toBe(r.tangencies[i]);
  }
  expect([a,b]).toEqual(before);
});

it("solves a tilted, non-orthogonal intersection with Trim=No and exact tangency", () => {
  const c = line("c",p(-4,-4,4),p(6,6,14));
  const r = filletPickedLines(a,c,p(4,0),p(2,2,10),1,false);
  if (!r.ok) throw Error(r.error);
  expect(r.lines).toEqual([a,c]);
  expect(r.lines[0]).not.toBe(a);
  expect(r.tangencies[0].x).toBeCloseTo(1/Math.tan(Math.acos(1/Math.sqrt(3))/2),11);
  r.tangencies.forEach((v,i) => {
    const radial = subPt(toPt(v),toPt(r.center)), endpoints = r.lines[i]!.points;
    expect(lengthPt(radial)).toBeCloseTo(1,11);
    expect(dotPt(radial,subPt(toPt(endpoints[1]!),toPt(endpoints[0]!)))).toBeCloseTo(0,11);
  });
});

it("accepts a gap only if the true tangencies are on both finite segments", () => {
  const c = line("c",p(.5,0),p(6,0)), d = line("d",p(0,.3),p(0,6));
  expect(filletPickedLines(c,d,p(4,0),p(0,4),1).ok).toBe(true);
  expect(filletPickedLines(c,d,p(4,0),p(0,4),.4).ok).toBe(false);
});

it("rejects ambiguous intersection, off-line picks, duplicate ownership, oversize, parallel and skew", () => {
  for (const result of [
    filletPickedLines(a,b,p(0,0),p(0,2),1),
    filletPickedLines(a,b,p(2,.1),p(0,2),1),
    filletPickedLines(a,b,p(7,0),p(0,2),1),
    filletPickedLines(a,{...b,id:"a"},p(2,0),p(0,2),1),
    filletPickedLines(a,b,p(2,0),p(0,2),5),
    filletPickedLines(a,line("c",p(-2,2),p(2,2)),p(1,0),p(1,2),1),
    filletPickedLines(a,line("c",p(0,-2,9),p(0,2,9)),p(1,0),p(0,1,9),1),
  ]) expect(result.ok).toBe(false);
});
