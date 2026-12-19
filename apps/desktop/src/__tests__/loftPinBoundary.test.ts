import {expect,it} from "vitest";
import {buildCatalog} from "../core/blueprint/catalog";
import {exactBlueprintPreviewRequestV2} from "../core/blueprint/exactBlueprintPreviewV2";
import {persistedCurveGraph} from "./fixtures/curveBlueprintContracts";

it.each([["loftListOnA","a"],["loftListOnC","c"]] as const)(
  "preserves legacy list wire %s verbatim without coercing its target pin", (key,pin)=>{
    const original=persistedCurveGraph(key),catalog=buildCatalog();
    expect(catalog.find(n=>n.kind==="list.collect_curves")?.outputs.find(p=>p.id==="curves")?.pin_type).toBe("CurveList");
    expect(catalog.find(n=>n.kind==="solid.loft_sections")?.inputs.find(p=>p.id===pin)?.pin_type).toBe("Curve");
    const expected={id:"wall-"+pin,from_node:"collect",from_pin:"curves",to_node:"wall",to_pin:pin};
    expect(original.wires).toContainEqual(expected);
    const plan=exactBlueprintPreviewRequestV2(original,kind=>kind==="solid.loft_sections"?["geometry"]:[],.001,kind=>kind==="output.viewport");
    expect(plan).toMatchObject({ok:true,value:{graph:original,outputs:[{node:"wall",port:"geometry"}]}});
    // This client boundary keeps the graph. The Rust adapter regression checks refusal.
  },
);
it("preserves both complete and lone section inputs for the separate list loft node",()=>{
  const full=persistedCurveGraph("loftWholeList"), lone=persistedCurveGraph("loftOne");
  expect(full.nodes.find(n=>n.id==="wall")?.kind).toBe("list.loft_curve_list");
  expect(full.wires.filter(w=>w.to_node==="collect").map(w=>w.from_node)).toEqual(["bottom","top"]);
  expect(lone.wires.filter(w=>w.to_node==="collect").map(w=>w.from_node)).toEqual(["bottom"]);
  expect(lone.wires.find(w=>w.to_node==="wall")?.to_pin).toBe("curves");
});
