import { expect, it } from "vitest";
import { evaluateV9Node } from "./v9Eval";

function offset(xy: number[][], d: number, z=3) {
  const points = xy.map(([x,y]) => ({x,y,z}));
  const pin = evaluateV9Node("curve.offset_2d_miter", {
    curve: { kind:"Curve", value:{kind:"Polyline",points,closed:false} },
    distance: {kind:"Float",value:d},
  })?.curve;
  if (pin?.kind !== "Curve") throw Error("expected one curve");
  expect(pin.value.closed).toBe(false);
  return pin.value.points;
}

it("offsets each open tip by the signed XY normal only",()=>{
  for (const d of [.25,-.25]) {
    const points=offset([[0,0],[-3,-4]],d);
    expect(points).toHaveLength(2);
    points.forEach((p,i)=>{
      expect(p.x).toBeCloseTo(-3*i+.8*d,12);
      expect(p.y).toBeCloseTo(-4*i-.6*d,12);
      expect(p.z).toBe(3);
    });
  }
});

it("keeps the inner miter and ignores consecutive duplicate endpoints",()=>{
  for (const d of [.25,-.25]) {
    expect(offset([[1,2],[1,2],[1,6],[4,6],[4,6]],d)).toEqual([
      {x:1-d,y:2,z:3},{x:1-d,y:6+d,z:3},{x:4,y:6+d,z:3}
    ]);
  }
});

it("matches the native Offset command without changing the source", async () => {
  const { executeGapFillR610Command } = await import("../../rhino/gapFillR610");
  const sourcePoints = [{x:0,y:0,z:7},{x:4,y:0,z:7},{x:4,y:3,z:7}];
  const points = sourcePoints.map(point => Object.freeze({ ...point }));
  Object.freeze(points);
  const curve = {id:"elbow",kind:"Polyline" as const,closed:false,points};
  const created: typeof points[] = [];
  const handled = executeGapFillR610Command("offset","Distance=250mm",{
    offsetCurveLease: {
      source: curve,
      current: () => true,
      commit: row => { created.push(row.points); return true; },
    },
    addCurves: () => { throw new Error("Offset bypassed its authorized commit."); },
  });
  expect(handled).toBe(true);
  expect(created).toEqual([offset([[0,0],[4,0],[4,3]],.25,7)]);
  expect(created).toEqual([[{x:0,y:.25,z:7},{x:3.75,y:.25,z:7},{x:3.75,y:3,z:7}]]);
  expect(curve.points).toEqual(sourcePoints);
});

it("keeps a graded path's interior setback equal to the XY setback at both tips", () => {
  const points = [{x:0,y:0,z:0},{x:3,y:0,z:4},{x:3,y:6,z:4}];
  for (const d of [.25,-.25]) {
    const pin = evaluateV9Node("curve.offset_2d_miter", {
      curve: {kind:"Curve",value:{kind:"Polyline",points,closed:false}},
      distance: {kind:"Float",value:d},
    })?.curve;
    if (pin?.kind !== "Curve") throw Error("expected one curve");
    expect(pin.value.points).toEqual([
      {x:0,y:d,z:0},{x:3-d,y:d,z:4},{x:3-d,y:6,z:4},
    ]);
  }
});
