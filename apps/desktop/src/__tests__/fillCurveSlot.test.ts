import { expect, it } from "vitest";
import { exportBlueprintToGhx, ghxCurveNotice } from "../core/blueprint/ghExport";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";
import { parseGhxString } from "../core/blueprint/ghImport";
import { fillCurveSlot } from "../core/blueprint/fillCurveSlot";
import { bv,sv,vecPin } from "../core/blueprint/catalog";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { deserializeTomo3DProject,serializeTomo3DProjectStrict } from "../core/projectIO";
import type { CurveData } from "../types/blueprint";

function sample() {
  const xml = `<Archive><DefinitionObjects>
    <Object><Container><Item name="InstanceGuid">11111111-1111-1111-1111-111111111111</Item>
      <Item name="Name">Curve</Item><Item name="ReferenceID">99999999-9999-9999-9999-999999999999</Item></Container></Object>
    <Object><Container><Item name="InstanceGuid">22222222-2222-2222-2222-222222222222</Item>
      <Item name="Name">Extrude</Item><Item name="Height">3</Item><Inputs><Param name="Curve">
      <Item name="Source">11111111-1111-1111-1111-111111111111</Item></Param></Inputs>
      <Outputs><Param name="Geometry"/></Outputs></Container></Object>
    </DefinitionObjects></Archive>`;
  const {graph} = parseGhxString(xml);
  const slot = graph.nodes.find(n=>n.kind==="curve.polyline")!;
  const dxf = ["0","SECTION","2","ENTITIES","0","LWPOLYLINE","8","Plan","90","4","70","1",
    "10","0","20","0","10","4000","20","0","10","4000","20","2000","10","0","20","2000",
    "0","ENDSEC","0","EOF"].join("\n");
  const curves = cadDocumentToScene(parseDxfText(dxf),{unitScaleOverride:0.001}).curves;
  return {graph,slot,curves};
}

it("copies the selected imported CAD profile once in scene coordinates, through Save and Extrude",()=>{
  const {graph,slot,curves} = sample();
  const before = JSON.stringify(graph);
  const next = fillCurveSlot(graph,slot,curves)!;
  expect(JSON.stringify(graph)).toBe(before);
  expect(next.wires).toBe(graph.wires);
  const current = next.nodes.find(n=>n.id===slot.id)!;
  expect(current.params.closed).toEqual({kind:"Bool",value:true});
  expect(fillCurveSlot(next,current,curves)).toBeNull();
  curves[0].points.length=0;
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({blueprint:next}));
  expect(saved.ok).toBe(true);
  if(!saved.ok) throw Error(saved.error);
  const reopened=saved.project.blueprint;
  const extrude=reopened.nodes.find(n=>n.kind==="solid.extrude")!;
  expect(reopened.nodes.find(n=>n.id===slot.id)?.params).toMatchObject({
    points_json:sv("[[0,0,0],[4,0,0],[4,2,0],[0,2,0],[0,0,0]]"),closed:bv(true),
  });
  expect(extrude.params.direction).toEqual(vecPin(0,0,3));
  expect(reopened.wires).toEqual(next.wires);
  expect(reopened.wires).toEqual(expect.arrayContaining([expect.objectContaining({
    from_node:slot.id,from_pin:"curve",to_node:extrude.id,to_pin:"curve",
  })]));
  const replay=exactBlueprintPreviewRequestV2(reopened,kind=>kind==="solid.extrude"?["geometry"]:[],.001,kind=>kind==="output.viewport");
  expect(replay).toMatchObject({ok:true,value:{graph:reopened,outputs:[{node:extrude.id,port:"geometry"}]}});
});

it("preserves 3D vertices and leaves open lines open",()=>{
  const {graph,slot} = sample();
  const line: CurveData = {id:"l",kind:"Line",closed:false,points:[{x:1,y:2,z:7},{x:5,y:2,z:11}]};
  const next = fillCurveSlot(graph,slot,[line])!;
  const n = next.nodes.find(n=>n.id===slot.id)!;
  expect(n.params.points_json).toEqual({kind:"String",value:"[[1,2,7],[5,2,11]]"});
  expect(n.params.closed).toEqual({kind:"Bool",value:false});
});

it("rejects stale, connected, ambiguous or unsafe selections",()=>{
  const {graph,slot,curves} = sample();
  expect(fillCurveSlot(graph,{...slot},curves)).toBeNull();
  expect(fillCurveSlot(graph,slot,[])).toBeNull();
  expect(fillCurveSlot(graph,slot,[...curves,...curves])).toBeNull();
  expect(fillCurveSlot(graph,slot,[{...curves[0],kind:"Nurbs"}])).toBeNull();
  expect(fillCurveSlot(graph,slot,[{...curves[0],points:[{x:NaN,y:1,z:0}]}])).toBeNull();
  graph.wires.push({id:"w",from_node:"other",from_pin:"text",to_node:slot.id,to_pin:"points_json"});
  expect(fillCurveSlot(graph,slot,curves)).toBeNull();
});

it("warns about lost stored curve data without logging coordinates or changing GHX", () => {
  const { graph, slot, curves } = sample();
  expect(ghxCurveNotice(graph, false)).toBeNull();
  const filled = fillCurveSlot(graph, slot, curves)!;
  const { xml } = exportBlueprintToGhx(filled);
  const retained=filled.nodes.find(n=>n.id===slot.id)!;
  expect(retained.params.points_json).not.toEqual(sv("[]"));
  const reimported=parseGhxString(xml);
  // GHX carries a PolyLine component and wire, but not the private stored point list.
  const lost=reimported.graph.nodes.find(n=>n.kind==="list.polyline_from_points");
  expect(lost).toBeDefined();
  expect(lost?.params.points_json).toBeUndefined();
  expect(lost?.params.points).toBeUndefined();
  expect(reimported.graph.wires).toEqual(expect.arrayContaining([expect.objectContaining({
    from_node:lost?.id,from_pin:"curve",to_pin:"curve",
  })]));
  for (const zh of [true, false]) {
    const notice = ghxCurveNotice(filled, zh);
    expect(notice).toContain(".tomo3d.json");
    // The native extension contains a digit. No other digits or coordinate data may appear.
    expect(notice!.replace(".tomo3d.json", "")).not.toMatch(/points_json|\[|\d/);
  }
  expect(exportBlueprintToGhx(filled).xml).toBe(xml);
});
