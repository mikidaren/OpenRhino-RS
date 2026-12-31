import {expect,it} from "vitest";
import {buildCatalog} from "./catalog";
import {blueprintNodeHelp} from "./blueprintComponentHelp";
import {nativeBlueprintCurveLineage,supportedBlueprintVisualPorts} from "./blueprintVisualPorts";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import type {BlueprintGraph} from "../../types/blueprint";
const n=(id:string,kind:string)=>({id,kind,position:[0,0] as [number,number],params:{}});
const w=(from_node:string,from_pin:string,to_node:string,to_pin:string)=>({id:from_node+to_node+to_pin,from_node,from_pin,to_node,to_pin});
it("plans actual native Rebuild and Sub Curve output wires as curves, not Bake bodies",()=>{
 const graph:BlueprintGraph={version:"1",name:"curve edits",description:"",nodes:[n("source","curve.line"),n("rebuild","nurbs.rebuild_curve"),n("subset","curve.sub_curve"),n("move","transform.move"),n("sink","output.curve_preview")],wires:[w("source","curve","rebuild","curve"),w("rebuild","curve","subset","curve"),w("subset","curve","move","geometry"),w("move","geometry","sink","curve")]};
 expect(supportedBlueprintVisualPorts("nurbs.rebuild_curve")).toEqual(["curve"]);
 expect(supportedBlueprintVisualPorts("curve.sub_curve")).toEqual(["curve"]);
 const lineage=nativeBlueprintCurveLineage(graph);
 expect(lineage("move","geometry")).toBe(true);
 expect(lineage("rebuild","nurbs_curve")).toBe(false);
 const plan=exactBlueprintPreviewRequestV2(graph,()=>[],.001,()=>true,supportedBlueprintVisualPorts,k=>k==="transform.move"?["geometry"]:supportedBlueprintVisualPorts(k));
 expect(plan.ok&&plan.value.outputs).toEqual([{node:"move",port:"geometry",body:"blueprint-preview:1"}]);
});
it("explains fit and original parameter fractions accurately in both languages",()=>{
 const catalog=buildCatalog(),rebuild=catalog.find(x=>x.kind==="nurbs.rebuild_curve")!,sub=catalog.find(x=>x.kind==="curve.sub_curve")!;
 expect(blueprintNodeHelp(rebuild,"zh-CN").steps.join(" ")).toContain("不保证形状完全不变");
 expect(blueprintNodeHelp(rebuild,"en").steps.join(" ")).toContain("periodic");
 expect(blueprintNodeHelp(sub,"zh-CN").steps.join(" ")).toContain("不是弧长比例");
 expect(blueprintNodeHelp(sub,"en").steps.join(" ")).toContain("parameter domain");
 expect(sub.description).toContain("parameter");
});
