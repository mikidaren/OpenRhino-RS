import { describe, expect, it } from "vitest";
import { bv, fv, vecPin } from "../core/blueprint/catalog";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { prepareExactBlueprintBakeV2 } from "../core/blueprint/exactBlueprintBakeV2";
import type { BlueprintGraph,CurveData,NodeInstance,PinValue,Wire } from "../types/blueprint";

let wireSeq = 0;
function node(
  id: string,
  kind: string,
  params: Record<string, PinValue> = {},
): NodeInstance {
  return { id, kind, position: [0, 0], params, label: null };
}
function wire(fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  wireSeq += 1;
  return { id: `w${wireSeq}`, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
}
function makeGraph(nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph {
  return { version: "1.0", name: "move-extrude-type-guard", description: "", nodes, wires };
}

function rectangleCurve(width: number, depth: number): CurveData {
  const hw = width / 2;
  const hd = depth / 2;
  return {
    points: [
      { x: -hw, y: -hd, z: 0 },
      { x: hw, y: -hd, z: 0 },
      { x: hw, y: hd, z: 0 },
      { x: -hw, y: hd, z: 0 },
    ],
    closed: true,
    kind: "Rectangle",
  };
}

const extrudeParams = { direction: vecPin(0, 0, 3), cap: bv(true) };



function throughMove(source:NodeInstance) {
  return makeGraph([source,node("move","transform.move",{offset:vecPin(1,2,0)}),node("extrude","solid.extrude",extrudeParams)],
   [wire(source.id,source.kind==="solid.box"?"geometry":"curve","move","geometry"),wire("move","geometry","extrude","curve")]);
}
const badCases=[
 ["solid routed through Move",throughMove(node("box","solid.box",{width:fv(2),depth:fv(2),height:fv(2)})),"curve expects the curve output"],
 ["curve routed through Move",throughMove(node("rect","curve.rectangle",{width:fv(4),depth:fv(3)})),"curve expects the curve output"],
 ["literal CurveList",makeGraph([node("extrude","solid.extrude",{...extrudeParams,
   curve:{kind:"CurveList",value:[rectangleCurve(4,3),rectangleCurve(2,2)]}})]),"unproven literal geometry on curve"],
] as const;

describe("exact Blueprint Extrude transport refusals",()=>{
 it.each(badCases)("does not publish fake geometry or a bake for %s",async(_,graph,diagnostic)=>{
   let attempts=0;
   const before=JSON.stringify(graph);
   const evaluate=createExactBlueprintEvaluatorV2({
     catalog:async()=>JSON.stringify({"solid.box":["geometry"],"transform.move":["geometry"],"solid.extrude":["geometry"]}),
     evaluate:async q=>{
       attempts++;
       expect(JSON.parse(q)).toMatchObject({graph,outputs:[{node:"extrude",port:"geometry"}]});
       return JSON.stringify({ok:false,error:{code:"unsupported",message:diagnostic}});
     },
   });
   const r=await evaluate(graph);
   expect(r).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},diagnostics:[{severity:"error",message:diagnostic}]});
   const publication={graph,evaluationRevision:1,...r.exactBlueprint!};
   expect(prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"doc",revision:1},()=>{throw Error("must not mint");}))
     .toEqual({kind:"rejected",reason:"unavailable"});
   expect(attempts).toBe(1);
   expect(JSON.stringify(graph)).toBe(before);
 });
});
