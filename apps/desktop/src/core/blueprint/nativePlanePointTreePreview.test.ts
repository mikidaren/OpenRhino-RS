import { expect,it } from "vitest";
import {supportedBlueprintVisualPorts} from "./blueprintVisualPorts";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {blueprintNodeHelp} from "./blueprintComponentHelp";
import {buildCatalog} from "./catalog";
const node=(id:string,kind:string,preview=true)=>({id,kind,preview});
const plan=(nodes:ReturnType<typeof node>[],wires:Readonly<{from_node:string;from_pin:string;to_node:string;to_pin:string}>[]=[])=>{
  const request=exactBlueprintPreviewRequestV2({nodes,wires},()=>[],0.001,undefined,undefined,supportedBlueprintVisualPorts);
  if(!request.ok)throw Error(request.error.message);
  return request.value.outputs.map(p=>[p.node,p.port]);
};
const trees=["tree.partition_points","tree.flatten_points","tree.graft_points","tree.simplify_points","tree.shift_points","tree.replace_point_path_prefix"];
it("requests a true plane even while its axes drive native geometry, and honors the preview eye",()=>{
  const p=node("plane","plane.construct"),r=node("rect","curve.rectangle_plane");
  const links=[{from_node:"plane",from_pin:"plane",to_node:"rect",to_pin:"plane"}];
  expect(plan([p,r],links)).toEqual([["plane","plane"],["rect","curve"]]);
  expect(plan([{...p,preview:false},r],links)).toEqual([["rect","curve"]]);
});
it("requests the semantic points of all point tree operators and both Cross Reference lists, never arbitrary vectors",()=>{
  for(const kind of trees)expect(supportedBlueprintVisualPorts(kind),kind).toEqual(["points"]);
  expect(supportedBlueprintVisualPorts("list.cross_reference_points")).toEqual(["a","b"]);
  expect(supportedBlueprintVisualPorts("list.vectors_between_points")).toEqual([]);
  expect(supportedBlueprintVisualPorts("vector.unit_x")).toEqual([]);
  const p=node("partition",trees[0]),g=node("graft",trees[2]),f=node("flatten",trees[1]),c=node("cross","list.cross_reference_points");
  const links=[{from_node:"partition",from_pin:"points",to_node:"graft",to_pin:"points"},{from_node:"graft",from_pin:"points",to_node:"flatten",to_pin:"points"}];
  expect(plan([p,g,f,c],links)).toEqual([["flatten","points"],["cross","a"],["cross","b"]]);
  expect(plan([p,g,{...f,preview:false},c],links)).toEqual([["cross","a"],["cross","b"]]);
});
it("gives specific Chinese and English instructions for plane and point tree operators",()=>{
  const catalog=buildCatalog();
  for(const kind of ["plane.construct",...trees,"list.cross_reference_points"]){
    const spec=catalog.find(s=>s.kind===kind)!;
    for(const locale of ["zh-CN","en"] as const){
      const help=blueprintNodeHelp(spec,locale);
      expect(help.steps.length,kind+locale).toBeGreaterThanOrEqual(3);
    }
  }
  expect(blueprintNodeHelp(catalog.find(s=>s.kind==="plane.construct")!,"zh-CN").steps.join(" ")).toContain("右手");
  expect(blueprintNodeHelp(catalog.find(s=>s.kind==="tree.graft_points")!,"zh-CN").steps.join(" ")).toContain("空分支");
});
