import { expect,it } from "vitest";
import { gltfExportScope } from "./gltfExportScope";
const meshes=["near","far","private"].map(id=>({id}));
it("keeps both visible meshes without exporting the hidden one or falling back when all are hidden",()=>{
  expect(gltfExportScope(meshes,["private"],[],false,["far"]).map(m=>m.id)).toEqual(["near","far"]);
  expect(gltfExportScope(meshes,["near","far","private"],[],false,[])).toEqual([]);
});
it("does not replace a curve-only, hidden, or locked selection with the larger scope",()=>{
  expect(gltfExportScope(meshes,["private"],["near"],false,[])).toEqual([meshes[0]]);
  expect(gltfExportScope(meshes,[],[],true,[])).toEqual([]);
  expect(gltfExportScope(meshes,["private"],["private"],false,[])).toEqual([]);
  expect(gltfExportScope(meshes,[],["near"],false,["near"])).toEqual([]);
});
