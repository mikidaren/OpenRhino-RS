import { expect,it } from "vitest";
import type { EvaluationResult,TriMeshData } from "../types/blueprint";
import { accentBlueprintPreview,blueprintPreviewNodes } from "./blueprintLivePreview";

const mesh=(id:string):TriMeshData=>({id,name:"display",layer:"Default",color:[214,92,92],
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[],indices:[0,1,2],edges:[]});
const a=mesh("draw:a"), b=mesh("draw:b");
const result:EvaluationResult={meshes:[a,b],curves:[],diagnostics:[],timings:[],total_duration_ms:0,
  freecad_sync_requested:false,exactBlueprint:{complete:true,pins:[],visuals:[
    {entityId:a.id,node:"node:with::delimiter",port:"body"},{entityId:b.id,node:"other",port:"body"},
  ]}};

it("accents only the current Rust visual for the selected node without writing geometry",()=>{
  const map=blueprintPreviewNodes(result,result);
  expect(map.get(a.id)).toBe("node:with::delimiter");
  const display=accentBlueprintPreview(result,map,"node:with::delimiter")!;
  expect(display.meshes[0].color).toEqual([46,213,115]);
  expect(display.meshes[0].positions).toBe(a.positions);
  expect(display.meshes[1]).toBe(b);
  expect(a.color).toEqual([214,92,92]);
  expect(blueprintPreviewNodes(result,{...result}).size).toBe(0);
  expect(accentBlueprintPreview(result,blueprintPreviewNodes(result,null),"node:with::delimiter")).toBe(result);
});

it("ignores ambiguous and unrendered visual addresses, and preserves scientific colors",()=>{
  const data={...result,meshes:[{...a,vertexColors:[[71,88,91] as [number,number,number]]},b],
    exactBlueprint:{...result.exactBlueprint!,visuals:[...result.exactBlueprint!.visuals!,
      {entityId:b.id,node:"duplicate",port:"body"},{entityId:"unrendered",node:"ghost",port:"body"}]}};
  const map=blueprintPreviewNodes(data,data);
  expect([...map]).toEqual([[a.id,"node:with::delimiter"]]);
  expect(accentBlueprintPreview(data,map,"node:with::delimiter")).toBe(data);
});
