import {expect,it} from "vitest";
import { rectangleInsetGeometry } from "./rectangleInsetPull";
import { triangleMetrics } from "./triangleMetrics";
const points=[{x:1,y:0,z:0},{x:5,y:0,z:0},{x:5,y:4,z:0},{x:1,y:4,z:0}];

it("resolves adjacent coplanar ring and center from one owner's triangle IDs",()=>{
  const g=rectangleInsetGeometry(points,0.5)!;
  expect(g.triangleRegions.ring).toHaveLength(8);
  expect(g.triangleRegions.center).toHaveLength(2);
  expect(g.triangleRegions.walls).toHaveLength(0);
  expect(g.hit(g.triangleRegions.ring[0])).toEqual({kind:"ring"});
  expect(g.hit(g.triangleRegions.center[0])).toEqual({kind:"center"});
  expect(g.hit(-1)).toBeUndefined();
  expect(g.edges).toHaveLength(16);
});

for(const height of [2,-2]) it(`moves only the center and joins manifold sidewalls with signed height ${height}`,()=>{
  const base=rectangleInsetGeometry(points,0.5)!;
  const g=rectangleInsetGeometry(points,0.5,height)!;
  expect(g.hit(g.triangleRegions.walls[1][0])).toEqual({kind:"wall",edgeOrdinal:1});
  const positions=(t:number)=>g.indices.slice(t*3,t*3+3).map(j=>g.positions[j]);
  for(const t of g.triangleRegions.ring) expect(positions(t)).toEqual(base.indices.slice(t*3,t*3+3).map(j=>base.positions[j]));
  for(const t of g.triangleRegions.center) expect(positions(t).every(p=>p[2]===height)).toBe(true);
  expect(triangleMetrics(g.positions,g.indices).surfaceArea).toBeCloseTo(40,10);
  const edges=new Map<string,number[]>();
  for(let i=0;i<g.indices.length/3;i++) {
    const verts=positions(i);
    for(let j=0;j<3;j++) {
      const a=verts[j].join(","),b=verts[(j+1)%3].join(",");
      const key=[a,b].sort().join("/");
      edges.set(key,[...(edges.get(key)??[]),a<b?1:-1]);
    }
  }
  const open=[...edges].filter(([,v])=>v.length===1).map(([e])=>e).sort();
  expect(open).toEqual(["1,0,0/1,4,0","1,0,0/5,0,0","1,4,0/5,4,0","5,0,0/5,4,0"]);
  expect([...edges.values()].every(v=>v.length===1||(v.length===2&&v[0]===-v[1]))).toBe(true);
});

it("rejects unresolved signed movement rather than rendering a detached or collapsed wall",()=>{
  expect(rectangleInsetGeometry(points,0.5,1e-12)).toBeNull();
  expect(rectangleInsetGeometry(points,0.5,Infinity)).toBeNull();
  expect(rectangleInsetGeometry(points,0.5,Number.MAX_VALUE)).toBeNull();
  const angled=points.map(p=>({x:p.x*Math.SQRT1_2,y:p.y,z:p.x*Math.SQRT1_2+2000}));
  const oblique=rectangleInsetGeometry(angled,0.5,-2)!;
  expect(oblique.triangleRegions.walls).toHaveLength(4);
  expect(triangleMetrics(oblique.positions,oblique.indices).surfaceArea).toBeCloseTo(40,9);
});
