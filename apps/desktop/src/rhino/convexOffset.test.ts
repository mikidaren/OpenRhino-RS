import {expect,it} from "vitest";
import type {CurveData} from "../types/blueprint";
import {planarOffset} from "./openOffset";
import {createCurvePrimitive} from "../core/geometry/localOps";

function ring(...xy:[number,number][]): CurveData {
  return {kind:"Polyline",closed:true,points:xy.map(([x,y])=>({x,y,z:7}))};
}
const rect=ring([0,0],[4,0],[4,2],[0,2]);
function area({points}:CurveData){
  return points.reduce((s,p,i)=>{
    const q=points[(i+1)%points.length]!;
    return s+p.x*q.y-p.y*q.x;
  },0)/2;
}

it("keeps left/right signed by input direction, closed and at the same Z",()=>{
  for(const ccw of [true,false])for(const positive of [true,false]){
    const source={...rect,points:ccw ? rect.points : rect.points.slice().reverse()};
    const old=JSON.stringify(source);
    const result=planarOffset(source,positive?"250mm":"-25cm");
    expect(area(result.curve)).toBe((ccw?1:-1)*(ccw===positive?5.25:11.25));
    expect(result.ring).toBe((ccw?"CCW":"CW")+(ccw===positive?", inward":", outward"));
    expect(result.curve.closed).toBe(true);
    expect(result.curve.points.every(p=>p.z===7)).toBe(true);
    expect(JSON.stringify(source)).toBe(old);
  }
});
it("accepts a single exact closing copy without inserting a duplicate",()=>{
  const closed={...rect,points:[...rect.points,rect.points[0]!]};
  expect(planarOffset(closed,".25m").curve.points).toHaveLength(4);
});
it("refuses collapse and past-inradius flips, including both axes reversed",()=>{
  for(const d of ["1m","1.1m","2.25m"]) expect(()=>planarOffset(rect,d)).toThrow();
});
it("rejects concavity, collinear edges, crossings, non-polyline and non-horizontal inputs",()=>{
  const tilted=ring([0,0],[1,0],[1,1],[0,1]);tilted.points[2]!.z=8;
  const bad:CurveData[]=[tilted,{...rect,kind:"Circle"},
    ring([0,0],[4,0],[2,1],[4,2],[0,2]),ring([0,0],[1,0],[4,0],[4,2],[0,2]),
    ring([0,0],[4,2],[0,2],[4,0])];
  for(const source of bad)expect(()=>planarOffset(source,".25m")).toThrow();
});

it("offsets a native closed Rectangle on either side without altering its four source points",()=>{
  const source=createCurvePrimitive("rectangle",{width:6,height:4,center:[3,2,7]});
  expect(source.kind).toBe("Rectangle");
  const original=structuredClone(source);
  const inset=planarOffset(source,"Distance=250mm");
  const outset=planarOffset(source,"-250","mm");
  expect([inset.ring,outset.ring]).toEqual(["CCW, inward","CCW, outward"]);
  expect([area(inset.curve),area(outset.curve)]).toEqual([19.25,29.25]);
  expect(inset.curve.points.every(p=>p.z===7)).toBe(true);
  expect(planarOffset({...source,points:[...source.points,source.points[0]!]},"250mm").curve.points).toEqual(inset.curve.points);
  expect(source).toEqual(original);
});

it("does not accept a Rectangle tag instead of a closed, convex, horizontal four-corner shape",()=>{
  const source:CurveData={...rect,kind:"Rectangle"};
  expect(()=>planarOffset(source,"1.1m")).toThrow();
  for(const shape of [{...source,closed:false},{...source,points:source.points.slice(1)},
    {...source,points:[source.points[0]!,source.points[2]!,source.points[1]!,source.points[3]!]},
    {...source,points:source.points.map((p,i)=>({...p,z:p.z+Number(i===2)}))}])
    expect(()=>planarOffset(shape,".25m")).toThrow();
});
