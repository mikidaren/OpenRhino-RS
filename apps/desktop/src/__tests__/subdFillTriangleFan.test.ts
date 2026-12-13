import { describe,expect,it } from "vitest";
import type { SubDCage } from "../core/geometry/subd";
import { fillSubDTriangleFan } from "../core/geometry/subdFillTriangleFan";
import { fillSubDTriangulated } from "../core/geometry/subdFillTriangulated";

type XY=[number,number];
function fixture(p:XY[]) {
  const n=p.length;
  const cage:SubDCage={
    vertices:[0,1].flatMap(z=>p.map(([x,y]):[number,number,number]=>[x,y,z])),
    faces:p.map((_,i)=>[i,(i+1)%n,(i+1)%n+n,i+n]),
    creases:[[n,n+1]],softCreases:[[0,n,1,2]],
    level:2,smooth:true,layer:"Panelling",name:"Cap",color:[5,50,100],
  };
  return {cage,edges:p.map((_,i):XY=>[n+(i+1)%n,n+i]).reverse()};
}
describe("Fill TriangleFan visibility kernel",()=>{
  it("uses one new center and retains the original rim, other hole and crease tags",()=>{
    const {cage,edges}=fixture([[0,0],[4,0],[4,2],[0,2]]);
    const r=fillSubDTriangleFan(cage,edges);
    if(!r.ok) throw Error(r.error);
    expect(r.centerId).toBe(8);
    expect(r.cage.vertices[r.centerId]).toEqual([2,1,1]);
    expect(r.cage.faces.slice(0,4)).toEqual(cage.faces);
    expect(r.faceIds).toHaveLength(4);
    expect(r.faceIds.every(i=>r.cage.faces[i]![2]===8)).toBe(true);
    expect(r.cage.creases).toEqual(cage.creases);
    expect(r.cage.softCreases).toEqual(cage.softCreases);
    expect(cage.vertices).toHaveLength(8);
    expect(fillSubDTriangleFan(r.cage,edges).ok).toBe(false);
  });
  it("finds the valid corner kernel of a concave L even when the vertex mean lies outside",()=>{
    const {cage,edges}=fixture([[0,0],[5,0],[5,1],[1,1],[1,5],[0,5]]);
    const r=fillSubDTriangleFan(cage,edges);
    if(!r.ok) throw Error(r.error);
    const [x,y]=r.cage.vertices[r.centerId]!;
    expect(x>0 && x<1 && y>0 && y<1).toBe(true);
    let area=0;
    for(const i of r.faceIds) {
      const [a,b,c]=r.cage.faces[i]!.map(id=>r.cage.vertices[id]!);
      const signed=((b![0]-a![0])*(c![1]-a![1])-(b![1]-a![1])*(c![0]-a![0]))/2;
      expect(signed).toBeGreaterThan(0);
      area+=signed;
    }
    expect(area).toBeCloseTo(9);
  });
  it("rejects an unseeable U without silently triangulating, even though Triangulated is feasible",()=>{
    const {cage,edges}=fixture([[0,0],[4,0],[4,4],[3,4],[3,1],[1,1],[1,4],[0,4]]);
    const before=JSON.stringify(cage);
    expect(fillSubDTriangleFan(cage,edges).ok).toBe(false);
    expect(fillSubDTriangulated(cage,edges).ok).toBe(true);
    expect(JSON.stringify(cage)).toBe(before);
  });
  it("follows a tilted plane but refuses a warped or incomplete loop",()=>{
    const {cage,edges}=fixture([[0,0],[4,0],[4,2],[0,2]]);
    cage.vertices=cage.vertices.map(([x,y,z])=>[z-y,x,y+z]);
    const r=fillSubDTriangleFan(cage,edges);
    if(!r.ok) throw Error(r.error);
    const center=r.cage.vertices[r.centerId]!;
    [0,2,2].forEach((v,i)=>expect(center[i]).toBeCloseTo(v));
    expect(fillSubDTriangleFan(cage,edges.slice(1)).ok).toBe(false);
    cage.vertices[4]![2]+=0.1;
    expect(fillSubDTriangleFan(cage,edges).ok).toBe(false);
  });
});
