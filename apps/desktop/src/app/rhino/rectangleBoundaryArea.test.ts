import { expect, it } from "vitest";
import type { CurveData } from "../../types/blueprint";
import { formatMeasurement } from "../../core/measurement";
import { rectangleBoundaryArea } from "./rectangleBoundaryArea";

type Pt = [number,number,number];
const flat: Pt[] = [[0,0,0],[4,0,0],[4,3,0],[0,3,0]];
const tilted: Pt[] = [[0,0,0],[4,4,0],[4,4,3],[0,0,3]];
const curve = (points: Pt[], opts: Partial<CurveData> = {}): CurveData => ({
  kind:"Rectangle", closed:true, points:points.map(([x,y,z])=>({x,y,z})), ...opts,
});

it("measures world-space area in the requested square unit, not the projected basis",()=>{
  const a=rectangleBoundaryArea(curve(flat))!;
  const b=rectangleBoundaryArea(curve(tilted))!;
  expect(a).toBe(12);
  expect(b).toBeCloseTo(12*Math.SQRT2,12);
  expect(formatMeasurement(a,2,"mm")).toBe("12000000 mm²");
  expect(formatMeasurement(a,2,"ft")).toBe("129.166925001 ft²");
  expect(formatMeasurement(b,2,"ft")).toBe("182.669617146 ft²");
});

it("does not change the curve, and tolerates only an exact duplicate closing point",()=>{
  const source=curve([...tilted].reverse());
  const reversed=rectangleBoundaryArea(source)!;
  expect(reversed).toBeCloseTo(12*Math.SQRT2,12);
  const repeat=curve([...flat,flat[0]!]);
  const before=JSON.stringify(repeat);
  expect(rectangleBoundaryArea(repeat)).toBe(12);
  expect(JSON.stringify(repeat)).toBe(before);
  expect(rectangleBoundaryArea(curve([...flat,[0,0,1e-10]]))).toBeNull();
});

it("refuses open, nonplanar, self-crossing, degenerate and curved/ambiguous paths",()=>{
  const refused = [
    curve(flat,{closed:false}),curve(flat,{kind:"Polyline"}),curve(flat,{kind:"Polygon"}),curve(flat,{kind:"Circle"}),
    curve([[0,0,0],[4,0,0],[4,3,3],[0,3,0]]),
    curve([[0,0,0],[4,4,0],[0,5,0],[5,0,0]]),
    curve([[0,0,0],[4,0,0],[4,0,0],[0,3,0]]),
    curve([[0,0,0],[Infinity,0,0],[4,3,0],[0,3,0]]),
  ];
  for(const source of refused) expect(rectangleBoundaryArea(source)).toBeNull();
});
