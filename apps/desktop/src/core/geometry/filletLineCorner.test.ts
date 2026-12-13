import { expect, it } from "vitest";
import type { CurveData } from "../../types/blueprint";
import { dotPt, lengthPt, subPt, toPt, toVec3, type Pt } from "./math";
import { filletLineCorner } from "./filletLineCorner";

const origin: Pt = [3, 4, 8];
function line(id: string, end: Pt, start = origin): CurveData {
  return { id, name: id, layer: "Walls", color: [1,2,3], closed: false, kind: "Line", points: [toVec3(start), toVec3(end)] };
}
const a = line("A", [13,4,8]), b = line("B", [3,10,8]);

it.each([[false,false],[false,true],[true,false],[true,true]])("trims only the common ends: reversed=%s,%s", (ra,rb) => {
  const first = structuredClone(a), second = structuredClone(b);
  if (ra) first.points.reverse();
  if (rb) second.points.reverse();
  const r = filletLineCorner(first, second, 2);
  if (!r.ok) throw Error(r.error);
  expect(r.center.x).toBeCloseTo(5,12);
  expect(r.center.y).toBeCloseTo(6,12);
  expect(r.sweepRadians).toBeCloseTo(Math.PI/2,12);
  expect(r.lines[0].points[ra ? 0 : 1]).toEqual(a.points[1]);
  expect(r.lines[1].points[rb ? 0 : 1]).toEqual(b.points[1]);
  expect(r.lines[0].points[ra ? 1 : 0]).toEqual(r.arc.points[0]);
  expect(r.lines[1].points[rb ? 1 : 0]).toEqual(r.arc.points[r.arc.points.length - 1]);
  expect(r.lines.map(c => c.id)).toEqual(["A","B"]);
  expect(r.arc.id).toBeUndefined();
  expect(r.lines[0].layer).toBe("Walls");
  expect(r.lines[0].color).not.toBe(first.color);
  expect(r.arc.points[0]).not.toBe(r.lines[0].points[ra ? 1 : 0]);
  expect(first.points[ra ? 1 : 0]).toEqual(toVec3(origin));
});

it.each([[5,8,12],[1,8,12]] as Pt[])("exact non-orthogonal 3D tangency and radius with Trim=No (%i)", (x,y,z) => {
  const other = line("B",[x,y,z]);
  const r = filletLineCorner(a,other,1.25,false);
  if (!r.ok) throw Error(r.error);
  expect(r.lines).toEqual([a,other]);
  const center = toPt(r.center);
  for (const p of r.arc.points) expect(lengthPt(subPt(toPt(p),center))).toBeCloseTo(1.25,11);
  r.tangencies.forEach((p,i) => {
    const d = subPt(toPt(r.lines[i]!.points[1]!),origin);
    expect(dotPt(subPt(toPt(p),center),d)).toBeCloseTo(0,11);
  });
});

it("rejects collapse, non-Lines, duplicate IDs, disjoint and collinear lines without geometry", () => {
  for (const radius of [0,-1,NaN,Infinity,6,7]) expect(filletLineCorner(a,b,radius).ok).toBe(false);
  for (const other of [line("B",origin),line("B",[1,4,8]),line("B",[5,4,8]),line("B",[4,4,9],[4,4,7]),
    {...b,id:"A"}, {...b,closed:true}, {...b,kind:"Arc" as const}, {...b,points:[...b.points,b.points[1]!]}]) {
    expect(filletLineCorner(a,other,1).ok).toBe(false);
  }
});
