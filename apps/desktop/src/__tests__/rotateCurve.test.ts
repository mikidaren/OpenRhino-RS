import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../components/BlueprintCanvas";
import { resolveBlueprintBake } from "../core/blueprint/bakeOwnership";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import type { BlueprintGraph, NodeInstance, PinValue } from "../types/blueprint";

const geometry = {nodeKind:"transform.rotate_axis",pinType:"Geometry",pinId:"geometry"} as const;
const vec = (x:number,y:number,z:number):PinValue => ({kind:"Vec3",value:{x,y,z}});
const node = (id:string,kind:string,params:NodeInstance["params"]={}):NodeInstance => ({id,kind,params,position:[0,0]});
const profile = ():BlueprintGraph => ({
  version:"1.0", name:"Rotate profile", description:"",
  nodes:[
    node("event","event.on_build"),
    node("rect","curve.rectangle",{width:{kind:"Float",value:4},depth:{kind:"Float",value:2},center:vec(0,0,0)}),
    node("rot","transform.rotate_axis",{origin:vec(1,2,0),axis:vec(0,0,2),angle_deg:{kind:"Float",value:90}}),
    node("wall","solid.extrude",{direction:vec(0,0,3),cap:{kind:"Bool",value:true}}),
    node("vp","output.viewport",{name:{kind:"String",value:"Result"}}),
    node("cp","output.curve_preview"),
  ],
  wires:[
    ["event","exec","vp","exec"],["event","exec","cp","exec"],
    ["rect","curve","rot","geometry"],["rot","geometry","wall","curve"],
    ["rot","geometry","cp","curve"],["wall","geometry","vp","geometry"],
  ].map(([from_node,from_pin,to_node,to_pin],i)=>({id:String(i),from_node,from_pin,to_node,to_pin})),
});

it("admits only the supported single Curve ↔ Rotate Axis geometry pin",()=>{
  for (const nodeKind of ["curve.rectangle","solid.extrude"]) {
    const curve = {nodeKind,pinType:"Curve",pinId:"curve"} as const;
    expect(pinsCompatibleForWire(curve,geometry)).toBe(true);
    expect(pinsCompatibleForWire(geometry,curve)).toBe(true);
    expect(pinsCompatibleForWire({...curve,pinType:"CurveList"},geometry)).toBe(false);
    expect(pinsCompatibleForWire({...geometry,pinId:"axis"},curve)).toBe(false);
    for (const kind of ["transform.scale_xyz","transform.twist","solid.box"]) {
      expect(pinsCompatibleForWire({...geometry,nodeKind:kind},curve)).toBe(false);
    }
  }
});

it("rotates the closed profile around a non-origin axis and extrudes its actual points",()=>{
  const result = evaluateGraphLocal(profile());
  expect(result.diagnostics).toEqual([]);
  const baked = resolveBlueprintBake({result, revision:1}, result, {kind:"all",revision:1});
  if (!baked.ok) throw new Error(baked.reason);
  const curve = baked.curves.find(c=>c.bakeSource.nodeId==="rot")!;
  expect(curve.kind).toBe("Rectangle");
  expect(curve.closed).toBe(true);
  expect(curve.points[0].x).toBeCloseTo(4);
  expect(curve.points[0].y).toBeCloseTo(-1);
  const mesh = baked.meshes.find(m=>m.name==="Result")!;
  expect(mesh.bakeSource?.nodeId).toBe("wall");
  for (const [i,min,max] of [[0,2,4],[1,-1,3],[2,0,3]]) {
    const values = mesh.positions.map(p=>p[i]);
    expect(Math.min(...values)).toBeCloseTo(min);
    expect(Math.max(...values)).toBeCloseTo(max);
  }
});

it("does not reinterpret a rotated mesh as a curve",()=>{
  const g = profile();
  g.nodes[1].kind = "solid.box";
  g.wires[2].from_pin = "geometry";
  const result = evaluateGraphLocal(g);
  expect(result.meshes.some(m=>m.name==="Result" && m.positions.length>0)).toBe(false);
  expect(result.diagnostics.some(d=>d.node_id==="wall" && d.message.includes("rot.geometry"))).toBe(true);
});

it("admits a single Curve through Rotate Z about its own center pin, never a mesh as Curve",()=>{
  const z = {...geometry,nodeKind:"transform.rotate_z"};
  const curve = {nodeKind:"curve.rectangle",pinType:"Curve",pinId:"curve"} as const;
  expect(pinsCompatibleForWire(curve,z)).toBe(true);
  expect(pinsCompatibleForWire(z,{...curve,nodeKind:"solid.extrude"})).toBe(true);
  expect(pinsCompatibleForWire({...curve,pinType:"CurveList"},z)).toBe(false);
  expect(pinsCompatibleForWire({...z,pinId:"center"},curve)).toBe(false);
  const g = profile();
  g.nodes[2] = node("rot",z.nodeKind,{center:vec(1,2,0),angle_deg:{kind:"Float",value:90}});
  const actual = evaluateGraphLocal(g);
  const reference = evaluateGraphLocal(profile());
  expect(actual.diagnostics).toEqual([]);
  expect(actual.curves[0]).toMatchObject({kind:"Rectangle",closed:true});
  expect(actual.curves[0].points).toEqual(reference.curves[0].points);
  expect(actual.meshes.find(m=>m.name==="Result")?.positions).toEqual(reference.meshes.find(m=>m.name==="Result")!.positions);
  g.nodes[1].kind = "solid.box";
  g.wires[2].from_pin = "geometry";
  expect(evaluateGraphLocal(g).diagnostics.some(d=>d.node_id==="wall" && d.message.includes("rot.geometry"))).toBe(true);
});
