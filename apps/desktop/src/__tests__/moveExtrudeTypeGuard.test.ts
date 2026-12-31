import { describe, expect, it } from "vitest";
import { bv, fv, vecPin } from "../core/blueprint/catalog";
import { replayCurveFlow, bounds } from "./fixtures/nativeCurveFlowReplay";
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
const cases=[
 ["move-solid",throughMove(node("box","solid.box",{width:fv(2),depth:fv(2),height:fv(2)})),"Blueprint node extrude: curve expects the curve output"],
 ["move-curve",throughMove(node("rect","curve.rectangle",{width:fv(4),depth:fv(3)})),null],
 ["move-literal-list",makeGraph([node("extrude","solid.extrude",{...extrudeParams,
   curve:{kind:"CurveList",value:[rectangleCurve(4,3),rectangleCurve(2,2)]}})]),"Blueprint node extrude: unproven literal geometry on curve"],
] as const;

describe("exact Blueprint Extrude transport source boundaries",()=>{
 it.each(cases)("publishes only native geometry for %s",async(mode,graph,diagnostic)=>{
   const before=JSON.stringify(graph),replay=replayCurveFlow(mode);
   const r=await replay.evaluate(graph);
   const publication={graph,evaluationRevision:1,...r.exactBlueprint!};
   const bake=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"doc",revision:1},()=>"native-extrude");
   if(diagnostic){
     expect(r).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:true,pins:[{node:"extrude",port:"geometry",status:"failed"}]},diagnostics:[{node_id:"extrude",severity:"error",message:diagnostic}]});
     expect(bake).toEqual({kind:"rejected",reason:"unavailable"});
   }else{
     expect(r).toMatchObject({curves:[],exactBlueprint:{complete:true,pins:[{node:"extrude",port:"geometry",status:"ready"}]},diagnostics:[]});
     expect(r.meshes).toHaveLength(1);
     expect(bounds(r.meshes[0].positions)).toEqual([[-1,3],[.5,3.5],[0,3]]);
     expect(bake).toMatchObject({kind:"ready",request:{outputs:[{node:"extrude",port:"geometry",body:"native-extrude"}]}});
   }
   expect(r.blueprintVisuals).toBeUndefined();
   expect(replay.attempts()).toBe(1);
   expect(JSON.stringify(graph)).toBe(before);
 });
});
