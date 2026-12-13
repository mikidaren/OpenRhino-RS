import { expect, it } from "vitest";
import type { CurveData, Vec3 } from "../../types/blueprint";
import { chamferLines } from "./chamferLines";
import { lengthPt, subPt, toPt } from "./math";

const p = (x: number, y: number, z = 8) => ({ x,y,z });
const line = (id: string, from: Vec3, to: Vec3): CurveData => ({
  id, layer: "Plan", name: id, color: [12,34,56], kind: "Line", closed: false, points: [from,to],
});
const a = line("a",p(-6,0),p(6,0)), b = line("b",p(0,4),p(0,-4));

it.each([[1,1],[1,-1],[-1,1],[-1,-1]] as [number,number][])("retains side (%i,%i), preserving direction and ownership", (x,y) => {
  const originals = structuredClone([a,b]);
  const r = chamferLines(a,b,p(3*x,0),p(0,3*y),[2,1]);
  if (!r.ok) throw Error(r.error);
  expect(r.intersection).toEqual(p(0,0));
  expect(r.chamfer).toEqual({kind:"Line",closed:false,points:[p(2*x,0),p(0,y)]});
  expect(r.keep).toEqual([x>0?1:0,y>0?0:1]);
  for (const i of [0,1] as const) {
    const keep = r.keep[i], source = originals[i]!, result = r.lines[i];
    expect({...result,points:[]}).toEqual({...source,points:[]});
    expect(result.points[keep]).toEqual(source.points[keep]);
    expect(result.points[1-keep]).toEqual(r.chamfer.points[i]);
    expect(result.points[1-keep]).not.toBe(r.chamfer.points[i]);
    expect(result.color).not.toBe(i===0?a.color:b.color);
  }
  expect([a,b]).toEqual(originals);
});

it("measures independent 3D lengths on a tilted non-orthogonal corner; Trim=No leaves both intact", () => {
  const c = line("c",p(0,0),p(3,4,13));
  const r = chamferLines(c,a,p(1.5,2,10.5),p(-4,0),[3.25,1.125],false);
  if (!r.ok) throw Error(r.error);
  expect(r.lines).toEqual([c,a]);
  expect(r.lines[0]).not.toBe(c);
  expect(lengthPt(subPt(toPt(r.chamfer.points[0]!),toPt(r.intersection)))).toBeCloseTo(3.25,12);
  expect(r.chamfer.points[1]).toEqual(p(-1.125,0));
});

it("uses the supporting intersection without extending or collapsing either finite source", () => {
  const c = line("c",p(1,0),p(6,0)), d = line("d",p(0,1),p(0,5));
  const cut = (x: number,y: number) => chamferLines(c,d,p(3,0),p(0,3),[x,y]);
  expect(cut(2,3).ok).toBe(true);
  for (const x of [-1,0,.9,6,9,NaN,Infinity]) expect(cut(x,3).ok).toBe(false);
  for (const y of [.5,5,6,NaN]) expect(cut(2,y).ok).toBe(false);
});

it("rejects ambiguous picks, skew or parallel lines, non-lines, point segments and reused IDs", () => {
  const bad = (curve: CurveData,pick: Vec3) => chamferLines(a,curve,p(3,0),pick,[1,1]);
  expect(bad(b,p(0,0)).ok).toBe(false);
  expect(bad(b,p(1,2)).ok).toBe(false);
  expect(bad(line("c",p(0,1,9),p(0,4,9)),p(0,2,9)).ok).toBe(false);
  expect(bad(line("c",p(1,1),p(5,1)),p(2,1)).ok).toBe(false);
  expect(bad(line("c",p(0,1),p(0,1)),p(0,1)).ok).toBe(false);
  expect(bad({...b,id:"a"},p(0,2)).ok).toBe(false);
  expect(bad({...b,kind:"Arc"},p(0,2)).ok).toBe(false);
});
