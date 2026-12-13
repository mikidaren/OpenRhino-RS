import {it,expect} from "vitest";
import {computeQuantityTakeoff,formatTakeoffCsv} from "../core/takeoffCsv";
import type {TriMeshData, ArchObjectProps} from "../types/blueprint";

it("distinguishes unassigned block finishes from an explicit default, regardless of glass RGB",()=>{
  const meshes = ["named","empty","assigned","loose"].map((id):TriMeshData=>({
    id,name:id,layer:"Default",color:[159,201,218],opacity:0.38,roughness:0.08,metalness:0.12,
    positions:[[0,0,0],[0,1,0],[1,0,0]],indices:[0,1,2],normals:[],edges:[],
  }));
  const named:ArchObjectProps={category:"Wall",level:"L3",mark:"W1",comments:"",baseOffset:0,topOffset:0,materialId:"glass"};
  const summary=computeQuantityTakeoff(meshes,{named,assigned:{...named,materialId:"default"}},"m",undefined,
    new Map([["named","A"],["empty","B"],["assigned","C"]]));
  expect(summary.rows.map(r=>r.material)).toEqual(["glass","unassigned","default","default"]);
  expect(formatTakeoffCsv(summary)).toContain("empty,Default,Generic,,,unassigned,");
});
