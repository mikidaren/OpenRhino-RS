import {expect,it} from "vitest";
import {createSubDBoxCage,subdCageToMesh,type SubDCage} from "./geometry/subd";
import {computeQuantityTakeoff,formatTakeoffCsv} from "./takeoffCsv";
const box={...createSubDBoxCage(4,2,3),smooth:false};
const roof:SubDCage={...box,name:"Roof",vertices:[[0,0,3],[4,0,3],[4,2,3],[0,2,3]],faces:[[0,1,2,3]]};
function take(...items:SubDCage[]){
  return computeQuantityTakeoff(items.map((c,i)=>subdCageToMesh(c,String(i))),{},"m",new Map(items.map((c,i)=>[String(i),c])));
}
it("does not report the fictitious 8 cubic metres of an elevated open SubD",()=>{
  const result=take(roof);
  expect(result.rows[0]).toMatchObject({surfaceArea:8,volume:null});
  expect(result.totalVolume).toBeNull();
  expect(formatTakeoffCsv(result).match(/N\/A/g)).toHaveLength(4);
  const plain=computeQuantityTakeoff([subdCageToMesh(roof,"plain")],{},"m");
  expect(plain.totalVolume).toBeNull(); // The same open sheet without a cage is not a solid either.
});
it("preserves 4×2×3 closed mesh estimate, labels partial sums and rejects inconsistent winding",()=>{
  expect(take(box).grandTotal).toMatchObject({volume:24,surfaceArea:52});
  for(const pair of [[box,roof],[roof,box]]){
    const mixed=take(...pair);
    expect(mixed.grandTotal).toMatchObject({volume:24,surfaceArea:60,measuredCount:1,count:2});
    expect(formatTakeoffCsv(mixed)).toContain("24 (measured only 1/2)");
  }
  expect(take({...box,faces:box.faces.map((f,i)=>i?f:[...f].reverse())}).totalVolume).toBeNull();
});
