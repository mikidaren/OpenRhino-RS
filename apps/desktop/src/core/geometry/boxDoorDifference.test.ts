import { boxDoorDifference } from "./boxDoorDifference";
import { expect, it } from "vitest";
import { makeBox, meshTriangles } from "./meshBuilders";
import { meshCsg } from "./meshCsg";
import { conformBoxShell } from "./conformBoxShell";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { computeMeshStats } from "./localOps";
import { crossPt, dotPt, subPt, type Pt } from "./math";

const wall = () => makeBox(6,0.2,3.3,{x:3,y:0.1,z:1.65});
const door = () => makeBox(1,0.4,2.1,{x:2.7,y:0.1,z:1.05});

it.each([false,true])("cuts a floor-level doorway without cracks or threshold (through X: %s)", throughX => {
  const a=throughX ? makeBox(0.2,6,3.3,{x:-0.1,y:3,z:1.65}) : wall();
  const b=throughX ? makeBox(0.4,1,2.1,{x:-0.1,y:2.7,z:1.05}) : door();
  // Undo the exact quarter turn to compare all nine support planes.
  const local=([x,y,z]:Pt):Pt=>throughX ? [y,-x,z] : [x,y,z];
  const before=structuredClone([a,b]);
  const raw=meshCsg("Difference",a,b);
  const mesh=conformBoxShell(raw) ?? raw;
  expect(hasClosedTriangleShell(mesh)).toBe(true);
  expect([a,b]).toEqual(before);
  const stats=computeMeshStats(mesh);
  expect(stats.volume).toBeCloseTo(3.54,10);
  expect(stats.area).toBeCloseTo(39.96,10);

  // Every oriented face lies on one of the nine expected wall planes.
  const areas = new Map<string,number>();
  for (const face of meshTriangles(mesh)) {
    const [p,q,r]=face.map(i=>local(mesh.positions[i]));
    const n=crossPt(subPt(q,p),subPt(r,p));
    for (const i of face) expect(dotPt(n,local(mesh.normals[i]))).toBeGreaterThan(0);
    const axis=n.findIndex(v=>v!==0);
    expect(n.filter(v=>v!==0)).toHaveLength(1);
    const key=axis+":"+p[axis];
    areas.set(key,(areas.get(key)??0)+n[axis]/2);
    if (axis===1) {
      // Separating axes: each front/back triangle must miss the full opening.
      const tri=[p,q,r];
      const axes=[[1,0],[0,1],...tri.map((u,i)=>{
        const [x,,z]=subPt(tri[(i+1)%3],u);
        return [-z,x];
      })];
      expect(axes.some(([x,z])=>{
        const t=tri.map(v=>v[0]*x+v[2]*z);
        const hole=[2.2*x,3.2*x,2.2*x+2.1*z,3.2*x+2.1*z];
        return Math.max(...t)<=Math.min(...hole) || Math.max(...hole)<=Math.min(...t);
      })).toBe(true);
    }
    if (axis===2 && p[2]===0) expect([p,q,r].every(v=>v[0]<=2.2) || [p,q,r].every(v=>v[0]>=3.2)).toBe(true);
  }
  const expected={"0:0":-0.66,"0:6":0.66,"0:2.2":0.42,"0:3.2":-0.42,
    "1:0":-17.7,"1:0.2":17.7,"2:0":-1,"2:2.1":-0.2,"2:3.3":1.2};
  expect(areas.size).toBe(Object.keys(expected).length);
  for (const [key,value] of Object.entries(expected)) expect(areas.get(key)).toBeCloseTo(value,10);
});

it("requires a through-cut with both jambs, no sill and a surviving lintel", () => {
  const a=wall();
  const cutter=(x:number,y:number,z:number)=>makeBox(1,0.4,2.1,{x,y,z});
  expect(boxDoorDifference(a,cutter(2.7,0.1,1))).not.toBeNull(); // starts below base
  for (const b of [cutter(0.5,0.1,1),cutter(5.5,0.1,1),cutter(2.7,0.2,1),
    cutter(2.7,0.1,1.05+1e-12),cutter(2.7,0.1,-1.05),
    makeBox(1,0.4,4,{x:2.7,y:0.1,z:1.5})]) {
    expect(boxDoorDifference(a,b)).toBeNull();
    const turn=(m:typeof a)=>({...m,positions:m.positions.map(([x,y,z]):Pt=>[-y,x,z])});
    expect(boxDoorDifference(turn(a),turn(b))).toBeNull();
  }
  expect(boxDoorDifference(door(),a)).toBeNull();
});

it("does not replace broken, warped or non-box inputs with their bounds", () => {
  const a=wall();
  const b=door();
  const t=b.indices;
  for (const indices of [t.slice(3),[...t.slice(0,3).reverse(),...t.slice(3)],[...t.slice(3),...t.slice(3,6)]]) {
    expect(boxDoorDifference(a,{...b,indices})).toBeNull();
  }
  const warped=door();
  for (const p of warped.positions) if (p[0]===2.2 && p[1]<0 && p[2]===0) p[0]+=1e-12;
  expect(hasClosedTriangleShell(warped)).toBe(true);
  expect(boxDoorDifference(a,warped)).toBeNull();
  // Same 8 corners and closed topology but a twisted lower ring.
  const twisted=door();
  for (const p of twisted.positions) if (p[1]<0 && p[2]===0) p[0]=p[0]===2.2 ? 3.2 : 2.2;
  expect(hasClosedTriangleShell(twisted)).toBe(true);
  expect(boxDoorDifference(a,twisted)).toBeNull();
});

it("preserves positive orientation and the first mesh's material at survey coordinates", () => {
  const a=wall(), b=door();
  for (const m of [a,b]) for (const p of m.positions) {
    p[0]+=4100000;
    p[1]+=510000;
    p[2]+=123;
  }
  a.layer="Walls";
  a.color=[77,66,55];
  const result=meshCsg("Difference",a,b);
  expect(hasClosedTriangleShell(result)).toBe(true);
  expect(computeMeshStats(result).volume).toBeCloseTo(3.54,7);
  expect(result.layer).toBe("Walls");
  expect(result.color).toEqual(a.color);
});
