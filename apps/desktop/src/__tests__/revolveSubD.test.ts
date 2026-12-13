import { describe, expect, it } from "vitest";
import { revolveSubD, type RevolveSubDOptions } from "../core/geometry/revolveSubD";
import { subdCageToMesh, type SubDCage } from "../core/geometry/subd";
import { crossPt, dotPt, subPt, type Pt } from "../core/geometry/math";
import type { CurveData } from "../types/blueprint";

const zAxis: RevolveSubDOptions={axisStart:[0,0,0],axisEnd:[0,0,1],angle:360,segmentCount:8};
const curve=(points:Pt[],closed=false):CurveData=>({
  kind:"Polyline",closed,layer:"shell",points:points.map(([x,y,z])=>({x,y,z})),
});
const line=curve([[2,0,0],[2,0,5]]);
function boundaryCount(c:SubDCage) {
  const edges=new Map<string,number[]>();
  for (const f of c.faces) {
    expect(new Set(f).size).toBe(f.length);
    f.forEach((i,k)=>{
      const j=f[(k+1)%f.length], key=[Math.min(i,j),Math.max(i,j)].join(":");
      const signs=edges.get(key)??[];
      signs.push(i<j?1:-1);
      edges.set(key,signs);
    });
  }
  for (const signs of edges.values()) if (signs.length>1) {
    expect(signs.length).toBe(2);
    expect(signs[0]+signs[1]).toBe(0);
  }
  return [...edges.values()].filter(s=>s.length===1).length;
}
function near(point:Pt,expected:Pt) {
  point.forEach((x,i)=>expect(x).toBeCloseTo(expected[i],9));
}

describe("Revolve Output=SubD",()=>{
  it("wraps the last sector directly to the first, retaining the profile and open rims",()=>{
    const before=structuredClone(line), c=revolveSubD(line,zAxis);
    expect(c.vertices).toHaveLength(16);
    expect(c.faces).toHaveLength(8);
    expect(c.faces[7]).toEqual([14,0,1,15]);
    expect(boundaryCount(c)).toBe(16);
    near(c.vertices[4],[0,2,0]);
    expect(line).toEqual(before);
    expect(c.layer).toBe("shell");
    expect(subdCageToMesh(c,"probe").positions.every(p=>p.every(Number.isFinite))).toBe(true);
  });
  it("uses signed sweep, actual start offset and non-origin diagonal axis",()=>{
    const c=revolveSubD(curve([[1,2,5],[2,3,5]]), {
      axisStart:[1,2,3],axisEnd:[3,4,3],startAngle:90,angle:-90,segmentCount:3,
    });
    expect(c.vertices).toHaveLength(8);
    expect(c.faces).toHaveLength(3);
    near(c.vertices[0],[1+Math.SQRT2,2-Math.SQRT2,3]);
    near(c.vertices[6],[1,2,5]);near(c.vertices[7],[2,3,5]);
    expect(boundaryCount(c)).toBe(8);
  });
  it("keeps outward winding for either sweep sign, and honors a reversed axis",()=>{
    for (const angle of [-90,90]) {
      const c=revolveSubD(line,{...zAxis,angle,segmentCount:1});
      const [a,b,d]=c.faces[0].map(i=>c.vertices[i]);
      expect(dotPt(crossPt(subPt(b,a),subPt(d,a)),a)).toBeGreaterThan(0);
    }
    const reverse=revolveSubD(line,{...zAxis,axisEnd:[0,0,-1],angle:90,segmentCount:1});
    near(reverse.vertices[2],[0,-2,0]);
  });
  it("shares one vertex per axis endpoint, without repeated indices in pole fans",()=>{
    const profile=curve([[0,0,-1],[2,0,0],[0,0,1]]);
    const c=revolveSubD(profile,zAxis);
    expect(c.vertices).toHaveLength(10);
    expect(c.faces).toHaveLength(16);
    expect(c.faces.every(f=>f.length===3)).toBe(true);
    expect(boundaryCount(c)).toBe(0);
    expect(boundaryCount(revolveSubD(profile,{...zAxis,angle:150}))).toBe(4);
  });
  it("welds both seams of a closed profile and removes just one repeated endpoint",()=>{
    const ring=curve([[2,0,0],[3,0,0],[3,0,1],[2,0,1],[2,0,0]],true);
    const c=revolveSubD(ring,zAxis);
    expect(c.vertices).toHaveLength(32);
    expect(c.faces).toHaveLength(32);
    expect(boundaryCount(c)).toBe(0);
    expect(boundaryCount(revolveSubD(ring,{...zAxis,angle:270}))).toBe(8);
  });
  it("rejects unsafe spans, invalid axes, oversized cages and near-coincident partial ends",()=>{
    const invalid: Partial<RevolveSubDOptions>[]=[
      {axisEnd:[0,0,0]},{axisStart:[NaN,0,0]},{angle:0},{angle:361},{startAngle:NaN},
      {segmentCount:2},{segmentCount:8.5},{segmentCount:4097},{angle:360-1e-11},
    ];
    for (const o of invalid) expect(()=>revolveSubD(line,{...zAxis,...o})).toThrow();
  });
  it("rejects axis crossings, interior poles, nonmeridians, degeneracies and self intersections",()=>{
    const invalid: CurveData[]=[
      curve([]),curve([[0,0,0],[0,0,1]]),curve([[1,0,0],[-1,0,1]]),
      curve([[2,0,0],[0,0,1],[3,0,1]]),curve([[1,0,0],[0,1,0]]),
      curve([[2,0,0],[2,0,0]]),curve([[2,0,0],[Infinity,0,1]]),
      curve([[1,0,0],[3,0,2],[1,0,2],[3,0,0]]),curve([[1,0,0],[3,0,0],[2,0,0]]),
      curve([[1,0,0],[2,0,1],[0,0,2]],true),
    ];
    for (const p of invalid) expect(()=>revolveSubD(p,zAxis)).toThrow();
  });
});
