import { expect,it } from "vitest";
import { draftingVisibleGeometry } from "./draftingVisibility";
it("omits hidden layers, isolated and individually hidden geometry, but does not treat lock as hiding",()=>{
  const visible={id:"m",layer:"live",locked:true}, curve={id:"c",layer:"live"};
  const off={id:"new",layer:"off"};
  expect(draftingVisibleGeometry(
    [visible,off,{id:"private"},{id:"isolate"}],
    [curve,{id:"private"},{id:"sheet",layer:"off"}],
    [{name:"off",layerHidden:{meshIds:["old"]}}],["private","isolate"],["private"],
  )).toEqual({meshes:[visible],curves:[curve]});
});
