import { describe, expect, it } from "vitest";
import { subdCageToMesh, subdivideOnce, type SubDCage } from "../core/geometry/subd";
import { readSoftCreases } from "../core/geometry/subdSoftCrease";
import { knifeSubDStrip, type KnifeCrossing } from "../core/geometry/subdKnifeStrip";

function strip(): SubDCage {
  return {
    vertices:[[0,0,0],[1,0,0],[2,0,0],[3,0,0],[0,1,0],[1,1,0],[2,1,0],[3,1,0]],
    faces:[[0,1,5,4],[1,2,6,5],[2,3,7,6]],
    creases:[[0,4],[2,6],[6,7]], softCreases:[[1,5,1,3]],
    name:"Roof", layer:"Panels", color:[23,45,67], smooth:false, level:2,
  };
}
const hit = (a:number,b:number,t:number): KnifeCrossing => ({edge:[a,b],t});
const path = [hit(0,4,0.2),hit(5,1,0.25),hit(2,6,0.4)];
function checkCover(cage:SubDCage) {
  const mesh = subdCageToMesh(cage,"roof");
  let area = 0;
  for(let i=0;i<mesh.indices.length;i+=3){
    const [a,b,c] = mesh.indices.slice(i,i+3).map(j=>mesh.positions[j]!);
    const twice = (b![0]-a![0])*(c![1]-a![1])-(b![1]-a![1])*(c![0]-a![0]);
    expect(twice).toBeGreaterThan(0);
    area += twice/2;
  }
  expect(area).toBeCloseTo(3);
  const directed = cage.faces.flatMap(f=>f.map((v,i)=>[v,f[(i+1)%f.length]!]));
  for (const [a,b] of directed) {
    const p=cage.vertices[a!]!, q=cage.vertices[b!]!;
    const boundary = [0,1].some(k => p[k]===q[k] && (p[k]===0 || p[k]===(k===0?3:1)));
    expect(directed.filter(([x,y])=>x===b && y===a)).toHaveLength(boundary?0:1);
  }
}

describe("Knife: ordered selected-quad strip",()=>{
  it("splits both sides once per face, shares crossings and terminates without a T-junction",()=>{
    const input=strip(), result=knifeSubDStrip(input,[0,1],path);
    if(!result.ok) throw Error(result.error);
    const {cage}=result;
    expect(result.insertedVertices).toEqual([8,9,10]);
    expect(result.insertedEdges).toEqual([[8,9],[9,10]]);
    expect(result.facePairs).toEqual([[0,3],[1,4]]);
    expect(cage.vertices.slice(8)).toEqual([[0,.2,0],[1,.75,0],[2,.4,0]]);
    expect(cage.faces.map(f=>f.length)).toEqual([4,4,5,4,4]);
    expect(cage.faces[2]).toContain(10);
    expect(cage.creases).toEqual([[0,8],[8,4],[2,10],[10,6],[6,7]]);
    expect(cage.softCreases).toEqual([[1,9,1,2.5],[9,5,2.5,3]]);
    expect(readSoftCreases(cage.softCreases,cage.faces,cage.creases!)).toEqual(cage.softCreases);
    expect(cage.color).toEqual(input.color);
    expect(input).toEqual(strip());
    checkCover(cage);
    expect(subdivideOnce(cage).vertices.flat().every(Number.isFinite)).toBe(true);
  });
  it("keeps both adjacent faces unsplit and respects reverse hit directions",()=>{
    const r=knifeSubDStrip(strip(),[1],[hit(6,2,.25),hit(1,5,.5)]);
    if(!r.ok) throw Error(r.error);
    expect(r.cage.faces.map(f=>f.length)).toEqual([5,4,5,4]);
    expect(r.cage.vertices.slice(8)).toEqual([[2,.75,0],[1,.5,0]]);
    checkCover(r.cage);
  });
  it("follows the authored 3D edge, never a world-Z cutting plane",()=>{
    const input=strip();
    input.vertices[5]=[1,1,2];
    input.vertices[1]=[1,0,1];
    const r=knifeSubDStrip(input,[0],path.slice(0,2));
    if(!r.ok) throw Error(r.error);
    expect(r.cage.vertices[9]).toEqual([1,.75,1.75]);
    expect(r.cage.vertices.slice(0,8)).toEqual(input.vertices);
  });
  it("rejects branches, disjoint faces, repeated paths, corners, diagonals and invalid ratios atomically",()=>{
    const c=strip();
    const cases: [number[],KnifeCrossing[]][]=[
      [[],[]], [[1],path], [[0,0],path], [[0,2],path], [[0], [hit(0,4,.2),hit(4,5,.2)]],
      [[0], [hit(0,5,.2),hit(1,5,.3)]], [[0],[hit(0,4,.2),hit(4,0,.7)]],
      [[0,1,2],[...path,hit(1,5,.4)]], [[0,1],[path[0]!,path[2]!,path[1]!]],
    ];
    for(const t of [0,1,-1,2,Infinity,NaN]) cases.push([[0],[hit(0,4,t),hit(1,5,.5)]]);
    for(const [ids,hits] of cases) expect(knifeSubDStrip(c,ids,hits).ok).toBe(false);
    expect(c).toEqual(strip());
  });
  it("rejects non-manifold, incorrectly wound, non-quad, concave and degenerate strips",()=>{
    const paths=path.slice(0,2);
    for(const change of [
      (c:SubDCage)=>c.faces.push([5,1,3]),
      (c:SubDCage)=>c.faces[1]!.reverse(),
      (c:SubDCage)=>c.faces[0]!.pop(),
      (c:SubDCage)=>{ c.vertices[5]=[.2,.2,0]; },
      (c:SubDCage)=>{ c.vertices[4]=[0,0,0]; },
    ]) {
      const c=strip();change(c);
      expect(knifeSubDStrip(c,[0],paths).ok).toBe(false);
    }
  });
});
