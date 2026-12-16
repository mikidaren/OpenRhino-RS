import {expect,it} from "vitest";
import {openVisibilityCounts,openVisibilityHint} from "./openVisibilityHint";

it("counts the effective mask intersected with native objects, not raw ID counts or block definitions",()=>{
  const meshes=[{id:"same-id-is-a-mesh"},{id:"mesh-1"}];
  const curves=[{id:"same-id-is-a-mesh"},{id:"curve-1"},{}];
  const hiddenMeshes=Object.freeze(["same-id-is-a-mesh","same-id-is-a-mesh","obsolete","curve-1"]);
  const hiddenCurves=Object.freeze(["curve-1","obsolete"]);
  const counts=openVisibilityCounts(meshes,curves,hiddenMeshes,hiddenCurves);
  expect(counts).toEqual({total:5,visible:3,hidden:2});
  expect(hiddenMeshes).toHaveLength(4);
  expect(openVisibilityHint(counts,0,true)).toBe("工程显隐：共 5 个，未隐藏 3 个，隐藏 2 个。查看「图层 → 图层状态」。");
});

it("stays quiet for a blank or nearly fully visible document; calls out material hiding or several layer states",()=>{
  expect(openVisibilityHint({total:0,visible:0,hidden:0},2,false)).toBeNull();
  expect(openVisibilityHint({total:10,visible:10,hidden:0},0,false)).toBeNull();
  expect(openVisibilityHint({total:200,visible:199,hidden:1},1,false)).toBeNull();
  expect(openVisibilityHint({total:200,visible:190,hidden:10},0,false)).toContain("190 not hidden, 10 hidden");
  expect(openVisibilityHint({total:20,visible:15,hidden:5},0,false)).toContain("Layers → Layer States");
  expect(openVisibilityHint({total:20,visible:20,hidden:0},2,false)).toContain("20 not hidden, 0 hidden");
});
