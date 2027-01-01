import { describe, expect, it } from "vitest";
import {
  pinsCompatibleForWire,
  resolveCompatibleBlueprintWire,
  type WirePinEndpoint,
} from "../components/BlueprintCanvas";
import type { PinType,BlueprintGraph,NodeSpec,PinDirection } from "../types/blueprint";
import {packBlueprintCluster} from "../core/blueprint/blueprintClusters";
// @ts-expect-error -- Vite ?raw import
import rawCanvasSource from "../components/BlueprintCanvas.tsx?raw";

/**
 * transform.move ("Move") declares its geometry pins (id "geometry") as
 * Geometry, but at runtime it preserves the actual payload kind: a Curve fed
 * into Move — e.g. Rectangle's Curve output — stays a Curve on Move's output,
 * so it can feed Extrude's Curve input. Wiring must therefore accept
 * Curve <-> Geometry only when the Geometry side is a verified curve-preserving pin,
 * in either direction (dragging from the Curve pin or from the Move pin),
 * while generic Geometry -> Curve stays rejected everywhere else.
 */

function endpoint(pinType: PinType, pinId: string, nodeKind?: string): WirePinEndpoint {
  return { pinType, pinId, nodeKind };
}

/* Real catalog endpoints for the Rectangle -> Move -> Extrude chain. */
const rectangleCurveOut = endpoint("Curve", "curve", "curve.rectangle");
const moveGeometryIn = endpoint("Geometry", "geometry", "transform.move");
const moveGeometryOut = endpoint("Geometry", "geometry", "transform.move");
const extrudeCurveIn = endpoint("Curve", "curve", "solid.extrude");

describe("pinsCompatibleForWire: transform.move Curve passthrough", () => {
  it("accepts a Curve from Rectangle into the Move geometry input (both drag directions)", () => {
    // Wired forwards: Rectangle output -> Move input.
    expect(pinsCompatibleForWire(rectangleCurveOut, moveGeometryIn)).toBe(true);
    // Drag started on the Move input pin and dropped on Rectangle's output.
    expect(pinsCompatibleForWire(moveGeometryIn, rectangleCurveOut)).toBe(true);
  });

  it("accepts a Curve from the Move geometry output into Extrude (both drag directions)", () => {
    // Wired forwards: Move output -> Extrude input.
    expect(pinsCompatibleForWire(moveGeometryOut, extrudeCurveIn)).toBe(true);
    // Drag started on Extrude's Curve input and dropped on Move's output.
    expect(pinsCompatibleForWire(extrudeCurveIn, moveGeometryOut)).toBe(true);
  });

  it("rejects generic Geometry -> Curve everywhere else", () => {
    // A mesh-only transform still cannot supply a Curve.
    const twistGeometry = endpoint("Geometry", "geometry", "transform.twist");
    expect(pinsCompatibleForWire(twistGeometry, extrudeCurveIn)).toBe(false);
    expect(pinsCompatibleForWire(extrudeCurveIn, twistGeometry)).toBe(false);
    // A generic solid's Geometry output into a Curve input.
    const solidGeometryOut = endpoint("Geometry", "geometry", "solid.box");
    expect(pinsCompatibleForWire(solidGeometryOut, extrudeCurveIn)).toBe(false);
    expect(pinsCompatibleForWire(extrudeCurveIn, solidGeometryOut)).toBe(false);
    // Unknown owning node never qualifies for the exception.
    const unknownGeometry = endpoint("Geometry", "geometry");
    expect(pinsCompatibleForWire(rectangleCurveOut, unknownGeometry)).toBe(false);
    expect(pinsCompatibleForWire(unknownGeometry, rectangleCurveOut)).toBe(false);
  });

  it("requires the Move pin id to be exactly \"geometry\"", () => {
    const moveOtherPin = endpoint("Geometry", "offset", "transform.move");
    expect(pinsCompatibleForWire(rectangleCurveOut, moveOtherPin)).toBe(false);
    expect(pinsCompatibleForWire(moveOtherPin, extrudeCurveIn)).toBe(false);
  });

  it("does not extend the exception to list types or unrelated types", () => {
    const curveList = endpoint("CurveList", "curves", "curve.rectangle");
    const geometryListOut = endpoint("GeometryList", "geometry", "transform.move");
    expect(pinsCompatibleForWire(moveGeometryIn, curveList)).toBe(false);
    expect(pinsCompatibleForWire(curveList, moveGeometryIn)).toBe(false);
    expect(pinsCompatibleForWire(geometryListOut, extrudeCurveIn)).toBe(false);
    expect(pinsCompatibleForWire(extrudeCurveIn, geometryListOut)).toBe(false);
    const floatIn = endpoint("Float", "width", "curve.rectangle");
    expect(pinsCompatibleForWire(moveGeometryIn, floatIn)).toBe(false);
    expect(pinsCompatibleForWire(floatIn, moveGeometryOut)).toBe(false);
  });

  it("keeps all other validation unchanged", () => {
    // Same-type pairs, including generic Geometry <-> Geometry and Curve <-> Curve.
    expect(pinsCompatibleForWire(rectangleCurveOut, extrudeCurveIn)).toBe(true);
    const genericGeometry = endpoint("Geometry", "geometry", "solid.box");
    expect(pinsCompatibleForWire(genericGeometry, moveGeometryOut)).toBe(true);
    // Numeric interchange and single<->list base-type rules survive as before.
    expect(pinsCompatibleForWire(endpoint("Float", "a"), endpoint("Int", "b"))).toBe(true);
    expect(pinsCompatibleForWire(endpoint("Float", "b"), endpoint("FloatList", "a"))).toBe(true);
    expect(pinsCompatibleForWire(endpoint("CurveList", "a"), rectangleCurveOut)).toBe(true);
    expect(pinsCompatibleForWire(endpoint("GeometryList", "a"), genericGeometry)).toBe(true);
    // Exec stays exec-only; unrelated mismatches stay rejected.
    expect(pinsCompatibleForWire(endpoint("Exec", "then"), endpoint("Exec", "execute"))).toBe(true);
    expect(pinsCompatibleForWire(endpoint("Exec", "then"), endpoint("Float", "a"))).toBe(false);
    expect(pinsCompatibleForWire(endpoint("Float", "a"), endpoint("Bool", "b"))).toBe(false);
    expect(pinsCompatibleForWire(endpoint("Vec3", "center"), rectangleCurveOut)).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* Canvas wiring: both validators must route through the helper        */
/* ------------------------------------------------------------------ */

function segment(source: string, startMarker: string, endMarker: string): string {
  const start = source.indexOf(startMarker);
  const end = start >= 0 ? source.indexOf(endMarker, start) : -1;
  expect(start, `missing marker ${startMarker}`).toBeGreaterThanOrEqual(0);
  expect(end, `missing marker ${endMarker} after ${startMarker}`).toBeGreaterThan(start);
  return source.slice(start, end);
}

describe("BlueprintCanvas Curve/Geometry wiring", () => {
  const source = rawCanvasSource as string;
  const pin=(id:string,pin_type:PinType,direction:PinDirection)=>({id,name:id,pin_type,direction});
  const spec=(kind:string,inputs:ReturnType<typeof pin>[],outputs:ReturnType<typeof pin>[]):NodeSpec=>({kind,title:kind,category:"Solid",is_pure:true,description:"",inputs,outputs});
  const specs=[spec("curve.rectangle",[],[pin("curve","Curve","Output")]),
    spec("transform.move",[pin("geometry","Geometry","Input")],[pin("geometry","Geometry","Output")]),
    spec("solid.extrude",[pin("curve","Curve","Input")],[pin("geometry","Geometry","Output")]),
    spec("solid.box",[],[pin("geometry","Geometry","Output")])];
  const catalog=new Map(specs.map(s=>[s.kind,s]));
  const g:BlueprintGraph={version:"1",name:"wire",description:"",nodes:[
    {id:"rect",kind:"curve.rectangle",position:[0,0],params:{}},
    {id:"move",kind:"transform.move",position:[300,0],params:{}},
    {id:"extrude",kind:"solid.extrude",position:[600,0],params:{}},
    {id:"box",kind:"solid.box",position:[0,300],params:{}},
  ],wires:[{id:"a",from_node:"rect",from_pin:"curve",to_node:"move",to_pin:"geometry"},
    {id:"b",from_node:"move",from_pin:"geometry",to_node:"extrude",to_pin:"curve"}]};
  const ep=(nodeId:string,pinId:string,pinType:PinType,direction:PinDirection)=>({nodeId,pinId,pinType,direction});
  const r=ep("rect","curve","Curve","Output"),mIn=ep("move","geometry","Geometry","Input"),mOut=ep("move","geometry","Geometry","Output"),e=ep("extrude","curve","Curve","Input");
  it("routes both pointer hover and committing through one checked resolution, then commits canonical wire IDs",()=>{
    const create=segment(source,"const createWire","/* ---------------- window pointer handling");
    const move=segment(source,"const onMove","const onUp");
    expect(create).toContain("resolveCompatibleBlueprintWire(g,specByKindRef.current");
    expect(move).toContain("resolveCompatibleBlueprintWire(g,specByKindRef.current");
    expect(create).toContain("from_pin: resolved.from.pinId");expect(create).toContain("to_pin: resolved.to.pinId");
    expect(create).toContain("from_node: resolved.from.nodeId");expect(create).toContain("to_node: resolved.to.nodeId");
  });
  it("resolves ordinary endpoint kinds and pins on both gesture directions",()=>{
    expect(resolveCompatibleBlueprintWire(g,catalog,r,mIn)).toEqual({from:{nodeId:"rect",pinId:"curve",pinType:"Curve",nodeKind:"curve.rectangle"},to:{nodeId:"move",pinId:"geometry",pinType:"Geometry",nodeKind:"transform.move"}});
    expect(resolveCompatibleBlueprintWire(g,catalog,mIn,r)).toEqual(resolveCompatibleBlueprintWire(g,catalog,r,mIn));
    expect(resolveCompatibleBlueprintWire(g,catalog,e,mOut)).toEqual(resolveCompatibleBlueprintWire(g,catalog,mOut,e));
  });
  it("resolves typed proxy inputs/outputs to exactly the original pins; rejects wrong direction, spoofed/stale type, and generic solids",()=>{
    const packed=packBlueprintCluster(g,["move"],specs,"cluster","Move");
    const p=packed.clusters![0].ports;
    const pi=ep("cluster",p.find(x=>x.direction==="Input")!.id,"Geometry","Input");
    const po=ep("cluster",p.find(x=>x.direction==="Output")!.id,"Geometry","Output");
    expect(resolveCompatibleBlueprintWire(packed,catalog,r,pi)).toEqual(resolveCompatibleBlueprintWire(g,catalog,r,mIn));
    expect(resolveCompatibleBlueprintWire(packed,catalog,e,po)).toEqual(resolveCompatibleBlueprintWire(g,catalog,e,mOut));
    expect(resolveCompatibleBlueprintWire(packed,catalog,{...po,direction:"Input"},r)).toBeNull();
    expect(resolveCompatibleBlueprintWire(packed,catalog,{...po,pinType:"Curve"},e)).toBeNull();
    expect(resolveCompatibleBlueprintWire(packed,catalog,ep("box","geometry","Geometry","Output"),e)).toBeNull();
    const stale={...packed,clusters:packed.clusters!.map(c=>({...c,ports:c.ports.map(x=>x.direction==="Output"?{...x,pinType:"Curve" as const}:x)}))};
    expect(resolveCompatibleBlueprintWire(stale,catalog,po,e)).toBeNull();
    expect(resolveCompatibleBlueprintWire(stale,catalog,{...po,pinType:"Curve"},e)).toBeNull();
    expect(resolveCompatibleBlueprintWire(g,catalog,ep("rect","missing","Curve","Output"),mIn)).toBeNull();
  });
});
