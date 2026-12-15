import { expect,it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { buildSheetSvg,computeMake2D,defaultLayoutSheet } from "../viewport/drafting";

it.each([["top",3],["front",4]] as const)("projects a 2×3×4 solid's four perimeter edges in %s", (view,height)=>{
  const solid=makeBox(2,3,4,{x:70,y:80,z:90});
  const out=computeMake2D([solid],[],view,false);
  expect(out.visibleCount).toBe(4);
  expect(out.curves).toHaveLength(1);
  const pts=out.curves[0].points;
  expect(pts).toHaveLength(5);
  expect(pts[0]).toEqual(pts[4]);
  expect(new Set(pts.slice(0,4).map(p=>p.x+","+p.y)).size).toBe(4);
  const edges=pts.slice(0,-1).map((p,i)=>[Math.abs(p.x-pts[i+1].x),Math.abs(p.y-pts[i+1].y)]);
  expect(edges.map(e=>e.join(",")).sort()).toEqual([`0,${height}`,`0,${height}`,"2,0","2,0"]);
});

it("uses the same closed outline on a Top A1 layout sheet",()=>{
  const sheet={...defaultLayoutSheet(),paperSize:"A1" as const,details:[{id:"top",name:"Top",view:"top" as const,scale:50}]};
  const svg=buildSheetSvg(sheet,[makeBox(2,3,4,{x:0,y:0,z:0})],[]);
  const d=svg.match(/<path d="([^"]+)/)?.[1] ?? "";
  const pairs=[...d.matchAll(/[ML](-?\d+\.\d+) (-?\d+\.\d+)/g)].map(m=>[+m[1],+m[2]]);
  expect(pairs).toHaveLength(5);
  expect(pairs[0]).toEqual(pairs[4]);
  expect(pairs.slice(1).every(([x,y],i)=>(x===pairs[i][0])!==(y===pairs[i][1]))).toBe(true);
});
