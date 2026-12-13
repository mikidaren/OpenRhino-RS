import { it, expect } from "vitest";
import { createSubDCylinderCage, subdCageToMesh } from "../core/geometry/subd";
import { pairExactSubDLoops } from "./subDExactLoop";

function sample() {
  const body=createSubDCylinderCage(2,5,4);
  body.faces.pop();
  const cap={...body, vertices:body.vertices.slice(-4), faces:[[0,1,2,3]]};
  const a={cage:body,mesh:subdCageToMesh(body,"body"),first:[8,9],rest:[[10,11],[9,10],[11,8]]} as const;
  const b={cage:cap,mesh:subdCageToMesh(cap,"cap"),first:[1,0],rest:[[3,0],[1,2],[2,3]]} as const;
  return {a,b};
}

it("pairs the explicit seam using authored winding, without changing either input",()=>{
  const {a,b}=sample(), original=structuredClone([a,b]);
  expect(pairExactSubDLoops(a,b)).toEqual([[9,1],[8,0],[11,3],[10,2]]);
  expect([a,b]).toEqual(original);
});
it("rejects a cyclic shift or reversed face even though the two point sets coincide",()=>{
  const {a,b}=sample();
  expect(()=>pairExactSubDLoops(a,{...b,first:[1,2],rest:[[0,1],[2,3],[3,0]]})).toThrow(/seam/);
  b.cage.faces[0]!.reverse();
  expect(()=>pairExactSubDLoops(a,b)).toThrow(/winding/);
});
it("rejects duplicate edges, unmatched materials, tagged creases and an actual gap",()=>{
  const {a,b}=sample();
  expect(()=>pairExactSubDLoops(a,{...b,first:[1,2]})).toThrow(/distinct/);
  expect(()=>pairExactSubDLoops(a,{...b,mesh:{...b.mesh,metalness:0.5}})).toThrow(/appearance/);
  expect(()=>pairExactSubDLoops(a,{...b,cage:{...b.cage,creases:[[0,1]]}})).toThrow(/crease/);
  b.cage.vertices=b.cage.vertices.map(([x,y,z])=>[x,y,z+1e-6]);
  expect(()=>pairExactSubDLoops(a,b)).toThrow(/gap/);
});
