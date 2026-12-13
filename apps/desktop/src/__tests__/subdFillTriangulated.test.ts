import { describe, expect, it } from "vitest";
import { fillSubDTriangulated } from "../core/geometry/subdFillTriangulated";
import { fillSubDBoundary } from "../core/geometry/subdFill";
import { subdCageToMesh, type SubDCage } from "../core/geometry/subd";

type XY=[number,number];
const concave:XY[]=[[0,0],[4,0],[4,4],[3,4],[3,1],[1,1],[1,4],[0,4]];
function prism(points:XY[]=concave):SubDCage {
  const n=points.length;
  return {
    vertices:[0,1].flatMap(z=>points.map(([x,y]):[number,number,number]=>[x,y,z])),
    faces:points.map((_,i)=>[i,(i+1)%n,(i+1)%n+n,i+n]),
    creases:[[n,n+1]],softCreases:[[0,n,.2,3.4]],
    level:2, smooth:false, layer:"Facade",name:"Atrium",color:[25,50,100],
  };
}
function loop(n:number,start=n) {
  return Array.from({length:n},(_,i):XY=>[start+i,start+(i+1)%n]);
}
function fill(cage:SubDCage,edges:XY[]) {
  const result=fillSubDTriangulated(cage,edges);
  if (!result.ok) throw Error(result.error);
  return result;
}

// Independent separating-axis check: touching boundaries are allowed,
// positive-area pairwise overlap is not.
function overlaps(a:XY[],b:XY[]) {
  for(const tri of [a,b]) for(let i=0;i<3;i++) {
    const p=tri[i]!,q=tri[(i+1)%3]!;
    const project=([x,y]:XY)=>x*(p[1]-q[1])+y*(q[0]-p[0]);
    const u=a.map(project),v=b.map(project);
    if(Math.max(...u)<=Math.min(...v)+1e-9 || Math.max(...v)<=Math.min(...u)+1e-9) return false;
  }
  return true;
}
function check(points:XY[],expected:number) {
  const n=points.length, original=prism(points), before=JSON.stringify(original);
  const edges=loop(n).reverse().map(([a,b],i):XY=>i%2?[b,a]:[a,b]);
  const {faceIds,cage}=fill(original,edges);
  expect(faceIds).toHaveLength(n-2);
  expect(cage.vertices).toEqual(original.vertices);
  expect(cage.faces.slice(0,n)).toEqual(original.faces);
  expect(cage.creases).toEqual(original.creases);
  expect(cage.softCreases).toEqual(original.softCreases);
  expect(cage.softCreases![0]).not.toBe(original.softCreases![0]);
  expect(JSON.stringify(original)).toEqual(before);
  const triangles=faceIds.map(i=>cage.faces[i]!.map(v=>points[v-n]!));
  let area=0;
  for(const [i,tri] of triangles.entries()){
    expect(tri).toHaveLength(3);
    const [a,b,c]=tri;
    const signed=((b![0]-a![0])*(c![1]-a![1])-(b![1]-a![1])*(c![0]-a![0]))/2;
    expect(signed).toBeGreaterThan(0);
    area+=signed;
    for(const other of triangles.slice(0,i)) expect(overlaps(tri,other)).toBe(false);
  }
  expect(area).toBeCloseTo(expected);
  const directed=cage.faces.flatMap(f=>f.map((a,i)=>[a,f[(i+1)%f.length]!]));
  for(const [a,b] of directed){
    const count=directed.filter(([x,y])=>x===b && y===a).length;
    expect(count).toBe(a!<n && b!<n ? 0 : 1);
  }
  expect(fillSubDTriangulated(cage,edges).ok).toBe(false);
  expect(fillSubDTriangulated(cage,loop(n,0)).ok).toBe(true);
  expect(subdCageToMesh({...cage,smooth:true},"cap").positions.flat().every(Number.isFinite)).toBe(true);
}
describe("Fill Triangulated",()=>{
  it("tiles a U-shaped aperture without spanning its notch or touching the second rim",()=>{
    expect(fillSubDBoundary(prism(),loop(8)).ok).toBe(false);
    check(concave,10);
  });
  it("retains collinear authored knots, convex and triangular rims",()=>{
    check([[0,0],[1,0],[2,0],[2,1],[2,2],[0,2]],4);
    check([[0,0],[1,0],[1,1],[0,1]],1);
    check([[0,0],[2,0],[2,3]],3);
  });
  it("supports tilted planes far from the origin and both winding directions",()=>{
    for(const reversed of [false,true]){
      const c=prism();
      c.vertices=c.vertices.map(([x,y,z])=>[1e7+z-y,2e7+x,3e7+y+z]);
      if(reversed) c.faces.forEach(f=>f.reverse());
      const result=fill(c,loop(8));
      expect(result.faceIds).toHaveLength(6);
      expect(result.cage.vertices).toEqual(c.vertices);
    }
  });
  it("rejects nonplanar, duplicate, pinched, crossed and doubled-back geometry",()=>{
    const c=prism(); c.vertices[10]![2]=1.1;
    expect(fillSubDTriangulated(c,loop(8)).ok).toBe(false);
    for(const p of [
      [[0,0],[4,3],[0,3],[2,0]], [[0,0],[3,0],[1,0],[1,1],[0,1]],
      [[0,0],[4,0],[4,4],[2,0],[0,4]], [[0,0],[1,0],[1,0],[0,1]],
    ] as XY[][]) expect(fillSubDTriangulated(prism(p),loop(p.length)).ok).toBe(false);
  });
  it("rejects incomplete, repeated, branched, disjoint and inconsistently wound selections",()=>{
    const top=loop(8);
    for(const edges of [top.slice(1),[...top,[8,9]],[...top,[8,10]],[...top,...loop(8,0)]])
      expect(fillSubDTriangulated(prism(),edges as XY[]).ok).toBe(false);
    const c=prism();c.faces[1]!.reverse();
    expect(fillSubDTriangulated(c,top).ok).toBe(false);
    const bow=prism();bow.faces.push([8,2,5]);
    expect(fillSubDTriangulated(bow,top).ok).toBe(false);
  });
  it("distinguishes an aperture from the outside of a coplanar ring",()=>{
    const c=prism([[-2,-2],[2,-2],[2,2],[-2,2]]);
    c.vertices=c.vertices.map(([x,y,z])=>[z?x/2:x,z?y/2:y,0]);
    expect(fillSubDTriangulated(c,loop(4)).ok).toBe(true);
    expect(fillSubDTriangulated(c,loop(4,0)).ok).toBe(false);
  });
});
