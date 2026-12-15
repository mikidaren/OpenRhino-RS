import { expect, it } from "vitest";
import { crossPt, dotPt, lengthPt, subPt, type Pt } from "./math";
import { partitionRectangleInset } from "./rectangleInset";

const flat=[{x:1,y:0,z:0},{x:5,y:0,z:0},{x:5,y:4,z:0},{x:1,y:4,z:0}];
const area=(q: Pt[]) => {
  const [a,b,c,d]=q;
  return (lengthPt(crossPt(subPt(b,a),subPt(c,a)))+
    lengthPt(crossPt(subPt(c,a),subPt(d,a))))/2;
};

it("keeps a 4×4 outer rectangle and partitions it into 9 m² and 7 m² without overlap or uncovered area",()=>{
  const {outer,inner,ring}=partitionRectangleInset(flat,0.5)!;
  expect(outer).toEqual(flat.map(p=>[p.x,p.y,p.z]));
  expect(inner).toEqual([[1.5,0.5,0],[4.5,0.5,0],[4.5,3.5,0],[1.5,3.5,0]]);
  expect(area(inner)).toBe(9);
  expect(ring.reduce((a,t)=>a+area(t),0)).toBe(7);
  for(let i=0;i<4;i++) {
    expect(ring[i][2]).toBe(inner[(i+1)%4]);
    expect(ring[i][3]).toBe(inner[i]);
  }
});

it("preserves an elevated oblique plane and winding without XY assumptions",()=>{
  const points=flat.map(p=>({x:8+p.x*Math.SQRT1_2,y:9+p.y,z:12+p.x*Math.SQRT1_2}));
  const {outer,inner,ring}=partitionRectangleInset(points,0.5)!;
  const n=crossPt(subPt(outer[1],outer[0]),subPt(outer[3],outer[0]));
  for(const p of inner) expect(dotPt(n,subPt(p,outer[0]))).toBeCloseTo(0,10);
  for(const [a,b,c] of [inner,...ring]) expect(dotPt(n,crossPt(subPt(b,a),subPt(c,a)))).toBeGreaterThan(0);
  expect(area(inner)+ring.reduce((a,t)=>a+area(t),0)).toBeCloseTo(16,10);
});

it("rejects exterior, collapsed, non-finite, subprecision or nonrectangular input rather than inventing a loop",()=>{
  for(const d of [0,-1,2,2.1,Infinity,NaN,1e-12]) expect(partitionRectangleInset(flat,d)).toBeNull();
  expect(partitionRectangleInset(flat.map((p,i)=>i===2?{...p,z:0.01}:p),0.5)).toBeNull();
  expect(partitionRectangleInset(flat.map(p=>({...p,x:p.x+4e7})),1e-8)).toBeNull();
});
