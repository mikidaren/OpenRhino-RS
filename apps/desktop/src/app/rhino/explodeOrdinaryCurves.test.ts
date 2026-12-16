import { expect, it, vi } from "vitest";
import type { CurveData, Vec3 } from "../../types/blueprint";
import { stageExplodedCurves } from "./explodeOrdinaryCurves";

const point = (x: number, y = 0, z = 0): Vec3 => ({x,y,z});
const elbow: CurveData = {id:"elbow", kind:"Polyline", closed:false,
  layer:"Input", color:[23,76,151], points:[point(0),point(4),point(4,3)]};
const stage = (curves: CurveData[], next = () => "segment") =>
  stageExplodedCurves(curves,["segment","other"],next,()=>"Line","Default");

it("keeps ordered endpoints, layer and color, and allocates fresh distinct IDs",()=>{
  const pieces=stage([elbow]);
  expect(pieces?.map(x=>x.id)).toEqual(["segment_1","segment_2"]);
  expect(pieces?.map(x=>x.points)).toEqual([[point(0),point(4)],[point(4),point(4,3)]]);
  expect(pieces?.map(x=>[x.layer,x.color,x.kind])).toEqual([
    ["Input",[23,76,151],"Line"],["Input",[23,76,151],"Line"],
  ]);
  expect(pieces?.[0]?.points[0]).not.toBe(elbow.points[0]);
});

it("keeps the closing edge exactly once when the saved ring repeats its start",()=>{
  const pieces=stage([{...elbow,closed:true,points:[...elbow.points,point(0)]}]);
  expect(pieces?.map(x=>x.points)).toEqual([
    [point(0),point(4)],[point(4),point(4,3)],[point(4,3),point(0)],
  ]);
});

it("refuses the entire selection before allocating IDs on unsupported or invalid input",()=>{
  const next=vi.fn(()=> "segment");
  for(const invalid of [
    {...elbow,kind:"Circle" as const},
    {...elbow,kind:"Arc" as const},
    {...elbow,kind:"Line" as const},
    {...elbow,points:[point(0)]},
    {...elbow,points:[point(0),point(NaN)]},
    {...elbow,points:[point(0),point(0),point(1)]},
    {...elbow,closed:true,points:[...elbow.points,point(0),point(0)]},
  ]) expect(stage([elbow,invalid],next)).toBeNull();
  expect(next).not.toHaveBeenCalled();
});
