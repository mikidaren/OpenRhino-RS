import { describe, expect, it } from "vitest";
import { bv, fv, sv, vecPin } from "../core/blueprint/catalog";
import { exactBlueprintPreviewRequestV2 } from "../core/blueprint/exactBlueprintPreviewV2";
import { deserializeTomo3DProject,serializeTomo3DProjectStrict } from "../core/projectIO";
import { cloneMesh } from "../core/geometry/math";
import { makeBox } from "../core/geometry/meshBuilders";
import type {BlueprintGraph,NodeInstance,PinValue,Vec3,Wire} from "../types/blueprint";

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
function makeGraph(name: string, nodes: NodeInstance[], wires: Wire[]): BlueprintGraph {
  return { version: "1.0", name, description: "", nodes, wires };
}

const RECT_CENTER: Vec3 = { x: 1, y: 2, z: 3 };
const RECT_WIDTH = 6;
const RECT_DEPTH = 4;
const MOVE_OFFSET: Vec3 = { x: 10, y: -5, z: 2 };
const EXTRUDE_DIR: Vec3 = { x: 0, y: 0, z: 7 };

function rectangleNode(): NodeInstance {
  return node("rect", "curve.rectangle", {
    center: vecPin(RECT_CENTER.x, RECT_CENTER.y, RECT_CENTER.z),
    width: fv(RECT_WIDTH),
    depth: fv(RECT_DEPTH),
  });
}
function moveNode(): NodeInstance {
  return node("move", "transform.move", {
    offset: vecPin(MOVE_OFFSET.x, MOVE_OFFSET.y, MOVE_OFFSET.z),
  });
}

/** Rectangle curve -> Move geometry -> Extrude curve -> Viewport. */
function buildExtrudeGraph(): BlueprintGraph {
  return makeGraph(
    "curve-extrude-interop",
    [
      rectangleNode(),
      moveNode(),
      node("extrude", "solid.extrude", {
        direction: vecPin(EXTRUDE_DIR.x, EXTRUDE_DIR.y, EXTRUDE_DIR.z),
        cap: bv(true),
      }),
      node("viewport", "output.viewport", {
        name: sv("MovedExtrude"),
        layer: sv("Interop"),
      }),
    ],
    [
      wire("rect", "curve", "move", "geometry"),
      wire("move", "geometry", "extrude", "curve"),
      wire("extrude", "geometry", "viewport", "geometry"),
    ],
  );
}

/** Rectangle -> Move only, so the moved profile itself previews as a curve. */
function buildProfileGraph(): BlueprintGraph {
  return makeGraph(
    "curve-move-profile",
    [rectangleNode(), moveNode()],
    [wire("rect", "curve", "move", "geometry")],
  );
}

function buildRectangleOnlyGraph(): BlueprintGraph {
  return makeGraph("rectangle-only", [rectangleNode()], []);
}



function directExtrudeGraph(){
  const g=buildExtrudeGraph();
  return {...g,name:"direct-rectangle-extrude",nodes:g.nodes.filter(n=>n.id!=="move"),
    wires:[wire("rect","curve","extrude","curve"),g.wires[2]!]};
}
const MESH_OFFSET:Vec3={x:5,y:-2,z:1};
function boxMoveGraph(){
  return makeGraph("box-to-move",[
    node("box","solid.box",{width:fv(2),depth:fv(3),height:fv(4),center:vecPin(0,0,2)}),
    node("move","transform.move",{offset:vecPin(MESH_OFFSET.x,MESH_OFFSET.y,MESH_OFFSET.z)}),
    node("viewport","output.viewport",{name:sv("MovedBox")}),
  ],[wire("box","geometry","move","geometry"),wire("move","geometry","viewport","geometry")]);
}
const literalMeshMoveGraph=(geometry:PinValue)=>makeGraph("literal-mesh-move",[
  node("move","transform.move",{geometry,offset:vecPin(MESH_OFFSET.x,MESH_OFFSET.y,MESH_OFFSET.z)}),
  node("viewport","output.viewport",{name:sv("InputMovedBox")}),
],[wire("move","geometry","viewport","geometry")]);
function previewPlan(g:BlueprintGraph){
  return exactBlueprintPreviewRequestV2(g,k=>["solid.extrude","solid.box","transform.move"].includes(k)?["geometry"]:[],.001,k=>k==="output.viewport");
}

describe("authored Curve → Move → Extrude graph",()=>{
 it("preserves the ordered profile, Move and Extrude inputs across a cold project round-trip",()=>{
  const graph=buildExtrudeGraph(), before=JSON.stringify(graph);
  const reopened=deserializeTomo3DProject(serializeTomo3DProjectStrict({blueprint:graph}));
  expect(reopened.ok).toBe(true);
  if(!reopened.ok)throw Error(reopened.error);
  const copy=reopened.project.blueprint;
  expect(copy.nodes).toEqual(graph.nodes);
  expect(copy.wires).toEqual(graph.wires);
  expect(copy.nodes.find(n=>n.id==="rect")?.params).toEqual({
    center:vecPin(1,2,3),width:fv(6),depth:fv(4),
  });
  expect(copy.nodes.find(n=>n.id==="move")?.params.offset).toEqual(vecPin(10,-5,2));
  expect(copy.nodes.find(n=>n.id==="extrude")?.params).toEqual({direction:vecPin(0,0,7),cap:bv(true)});
  expect(previewPlan(copy)).toMatchObject({ok:true,value:{graph:copy,outputs:[{node:"extrude",port:"geometry"}]}});
  expect(JSON.stringify(graph)).toBe(before);
 });
 it("distinguishes a directly authored profile from the curve-valued Move dependency",()=>{
  const graph=directExtrudeGraph();
  expect(graph.wires).toEqual(expect.arrayContaining([expect.objectContaining({
    from_node:"rect",from_pin:"curve",to_node:"extrude",to_pin:"curve",
  })]));
  expect(previewPlan(graph)).toMatchObject({ok:true,value:{graph,outputs:[{node:"extrude",port:"geometry"}]}});
  expect(previewPlan(buildProfileGraph())).toMatchObject({ok:true,value:{outputs:[{node:"move",port:"geometry"}]}});
  expect(previewPlan(buildRectangleOnlyGraph())).toMatchObject({ok:false,error:{code:"noExactOutputs"}});
 });
});
describe("Blueprint Move source boundaries",()=>{
 it("requests a wired exact Box body without promoting its consumed preview output",()=>{
   const graph=boxMoveGraph(), before=JSON.stringify(graph);
   expect(previewPlan(graph)).toMatchObject({ok:true,value:{graph,outputs:[{node:"move",port:"geometry"}]}});
   expect(graph.wires[0]).toMatchObject({from_node:"box",from_pin:"geometry",to_node:"move",to_pin:"geometry"});
   expect(JSON.stringify(graph)).toBe(before);
 });
 it("retains an embedded mesh as a literal fixture, never as a Rust body token",()=>{
   const source=makeBox(2,3,4,{x:0,y:0,z:2}), before=cloneMesh(source);
   const graph=literalMeshMoveGraph({kind:"Geometry",value:source});
   const request=previewPlan(graph);
   expect(request).toMatchObject({ok:true,value:{graph,outputs:[{node:"move",port:"geometry"}]}});
   expect(graph.nodes[0]?.params.geometry).toEqual({kind:"Geometry",value:source});
   expect(source).toEqual(before);
 });
});
