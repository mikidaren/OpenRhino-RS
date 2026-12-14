import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { computeMeshStats, extrudeCurveLocal } from "../core/geometry/localOps";
import { extrudeCurveMesh, meshTriangles } from "../core/geometry/meshBuilders";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { crossPt, dotPt, subPt, type Pt } from "../core/geometry/math";

function imported(xy: number[][]) {
  const dxf = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LWPOLYLINE",8,"SLAB",90,xy.length,70,1,...xy.flatMap(([x,y])=>[10,x*1000,20,y*1000]),
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  return cadDocumentToScene(parseDxfText(dxf)).curves[0];
}

const L = [[0,0],[6,0],[6,1],[1,1],[1,4],[0,4]];
const U = [[0,0],[6,0],[6,4],[4,4],[4,1],[2,1],[2,4],[0,4]];
// Separating-axis test: shared boundary is allowed, positive-area overlap is not.
function outsideNotch(triangle: Pt[], left: number, right: number) {
  const rectangle = [[left,1],[right,1],[right,4],[left,4]];
  const axes = [[1,0],[0,1],...triangle.map((p,i)=>{
    const [x,y] = subPt(triangle[(i+1)%3],p);
    return [-y,x];
  })];
  return axes.some(([x,y])=>{
    const project = ([a,b]: number[])=>x*a+y*b;
    const tri = triangle.map(project), box = rectangle.map(project);
    return Math.max(...tri)<=Math.min(...box) || Math.max(...box)<=Math.min(...tri);
  });
}

for (const [ring, area, perimeter, left, right] of [[L,9,20,1,6], [U,18,26,2,4]] as const) {
  it.each([0.15,-0.15])(`keeps both ${area} m² caps out of the notch at height %s`, h => {
    const slab = imported(h>0 ? ring : [...ring].reverse());
    const mesh = extrudeCurveLocal(slab,h);
    const caps = new Map<number,number>();
    for (const [i,j,k] of meshTriangles(mesh)) {
      const [a,b,c] = [mesh.positions[i],mesh.positions[j],mesh.positions[k]];
      const n = crossPt(subPt(b,a),subPt(c,a));
      expect(dotPt(n,mesh.normals[i])).toBeGreaterThan(0);
      if (a[2] !== b[2] || a[2] !== c[2]) continue;
      expect(outsideNotch([a,b,c],left,right)).toBe(true);
      caps.set(a[2], (caps.get(a[2]) ?? 0) + n[2]/2);
    }
    expect(caps.get(0)).toBeCloseTo(-Math.sign(h)*area);
    expect(caps.get(h)).toBeCloseTo(Math.sign(h)*area);
    expect(hasClosedTriangleShell(mesh)).toBe(true);
    const stats = computeMeshStats(mesh);
    expect(stats.area).toBeCloseTo(area*2 + perimeter*Math.abs(h));
    expect(stats.volume).toBeCloseTo(area*Math.abs(h));
  });
}

it("keeps authored collinear knots on a YZ rim and works in either X direction", () => {
  const slab = imported([[0,0],[3,0],...U.slice(1)]);
  slab.points = slab.points.map(({x,y})=>({x:12,y:x,z:y}));
  for (const x of [-2,2]) {
    const mesh = extrudeCurveMesh(slab,{x,y:0,z:0},true);
    expect(hasClosedTriangleShell(mesh)).toBe(true);
    expect(computeMeshStats(mesh).volume).toBeCloseTo(36);
    expect(computeMeshStats(extrudeCurveMesh(slab,{x,y:0,z:0},false)).triangles).toBe(18);
  }
});

it("rejects crossings, touching, retraced edges, repeated knots and warped caps", () => {
  const warped = imported(U);
  warped.points[3].z = 0.02;
  for (const curve of [warped, imported([[0,0],[5,4],[0,4],[3,0]]),
    imported([[0,0],[6,0],[6,4],[4,0],[0,4]]), imported([[0,0],[6,0],[3,0],[3,4],[0,4]]),
    imported([...L,L[2]]), imported([[0,3],[2,-3],[-3,1],[3,1],[-2,-3]])]) {
    expect(extrudeCurveLocal(curve,1).positions).toHaveLength(0);
  }
});

it("retains the linear fan for dense convex plates and bounds expensive fallback", () => {
  const round = Array.from({length:2050},(_,i)=>{
    const t = i*2*Math.PI/2050;
    return [Math.cos(t), Math.sin(t)];
  });
  expect(computeMeshStats(extrudeCurveLocal(imported(round),1)).triangles).toBe(8200);
  const dense = U.flatMap(([x,y],i)=>Array.from({length:257},(_,k)=>{
    const [u,v] = U[(i+1)%U.length];
    return [x+(u-x)*k/257, y+(v-y)*k/257];
  }));
  expect(extrudeCurveLocal(imported(dense),1).positions).toHaveLength(0);
});
