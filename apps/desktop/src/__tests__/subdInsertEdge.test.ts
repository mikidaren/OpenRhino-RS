import { describe, expect, it } from "vitest";
import { insertSubDEdgeRing } from "../core/geometry/subdInsertEdge";
import type { SubDCage } from "../core/geometry/subd";
const strip:SubDCage={
 name:"fixture",layer:"Default",level:2,smooth:true,color:[10,20,30],
 vertices:[[0,0,0],[1,0,0],[2,0,0],[3,0,0],[0,2,0],[1,3,0],[2,4,0],[3,5,0]],
 faces:[[0,1,5,4],[1,2,6,5],[2,3,7,6]],creases:[[1,5],[0,1]],
};
describe("InsertEdge full quad ring",()=>{
 it("shares splits once and preserves creases and input",()=>{
  const before=structuredClone(strip);
  const r=insertSubDEdgeRing(strip,[1,5],.25);
  if(!r.ok)throw Error(r.error);
  expect(r.cage.faces).toHaveLength(6);
  expect(r.cage.vertices.slice(8).sort((a,b)=>a[0]-b[0])).toEqual([[0,.5,0],[1,.75,0],[2,1,0],[3,1.25,0]]);
  expect(r.cage.creases).toEqual([[1,8],[8,5],[0,1]]);
  expect(r.insertedEdges).toHaveLength(3);expect(strip).toEqual(before);
 });
 it("wraps a closed strip and rejects fake diagonals",()=>{
  const r=insertSubDEdgeRing({...strip,faces:[...strip.faces,[3,0,4,7]]},[1,5],.5);
  if(!r.ok)throw Error(r.error);
  expect(r.cage.faces).toHaveLength(8);expect(r.cage.vertices).toHaveLength(12);
  expect(insertSubDEdgeRing(strip,[0,7],.5)).toMatchObject({ok:false});
  expect(insertSubDEdgeRing(strip,[0,4],0)).toMatchObject({ok:false});
 });
});
