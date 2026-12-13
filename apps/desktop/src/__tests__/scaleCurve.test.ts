import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../components/BlueprintCanvas";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import type { BlueprintGraph, NodeInstance, PinValue } from "../types/blueprint";

const vec = (x:number,y:number,z:number):PinValue => ({kind:"Vec3",value:{x,y,z}});
function profile(factor:PinValue,kind="transform.scale"):BlueprintGraph {
  const node = (id:string,kind:string,params:NodeInstance["params"]={}):NodeInstance => ({id,kind,params,position:[0,0]});
  return {
    version:"1.0", name:"Scale profile", description:"",
    nodes:[
      node("event","event.on_build"),
      node("rect","curve.rectangle",{width:{kind:"Float",value:4},depth:{kind:"Float",value:2},center:vec(0,0,0)}),
      node("s",kind,{center:vec(1,2,0),factor}),
      node("wall","solid.extrude",{direction:vec(0,0,3),cap:{kind:"Bool",value:true}}),
      node("vp","output.viewport",{name:{kind:"String",value:"Result"}}),
      node("cp","output.curve_preview"),
    ],
    wires:[
      ["event","exec","vp","exec"],["event","exec","cp","exec"],
      ["rect","curve","s","geometry"],["s","geometry","wall","curve"],
      ["s","geometry","cp","curve"],["wall","geometry","vp","geometry"],
    ].map(([from_node,from_pin,to_node,to_pin],i)=>({id:String(i),from_node,from_pin,to_node,to_pin})),
  };
}

it("bridges single Curve only at Scale.geometry; Twist remains mesh-only",()=>{
  const scale={nodeKind:"transform.scale",pinType:"Geometry",pinId:"geometry"} as const;
  const curve={nodeKind:"solid.extrude",pinType:"Curve",pinId:"curve"} as const;
  expect(pinsCompatibleForWire(scale,curve)).toBe(true);
  expect(pinsCompatibleForWire(curve,scale)).toBe(true);
  expect(pinsCompatibleForWire({...curve,pinType:"CurveList"},scale)).toBe(false);
  expect(pinsCompatibleForWire({...scale,nodeKind:"transform.twist"},curve)).toBe(false);
});

it("scales about the actual center and keeps the closed profile for extrusion",()=>{
  for (const factor of [vec(2,2,2),{kind:"Float",value:2} as const]) {
    const result=evaluateGraphLocal(profile(factor));
    expect(result.diagnostics).toEqual([]);
    expect(result.curves.some(c=>c.kind==="Rectangle" && c.closed && c.points[0].x===-5 && c.points[0].y===-4)).toBe(true);
    const mesh=result.meshes.find(m=>m.name==="Result")!;
    expect([0,1,2].map(i=>Math.min(...mesh.positions.map(p=>p[i])))).toEqual([-5,-4,0]);
    expect([0,1,2].map(i=>Math.max(...mesh.positions.map(p=>p[i])))).toEqual([3,0,3]);
  }
});

it("refuses non-uniform, collapsed and twisted profiles without fabricating geometry",()=>{
  for (const g of [profile(vec(2,2,1)),profile(vec(0,0,0)),profile(vec(1,1,1),"transform.twist")]) {
    const result=evaluateGraphLocal(g);
    expect(result.diagnostics.some(d=>d.node_id==="s" && /uniform|Extrude first/.test(d.message))).toBe(true);
    expect(result.meshes.some(m=>m.name==="Result" && m.positions.length>0)).toBe(false);
  }
});

it("scales an elevated CAD polyline per axis without flattening the profile",()=>{
  const g = profile(vec(2,3,1));
  g.nodes[1].kind = "curve.polyline";
  g.nodes[1].params = {
    points_json:{kind:"String",value:"[[-2,-1,7],[2,-1,7],[2,1,7],[-2,1,7]]"},
    closed:{kind:"Bool",value:true},
  };
  const r = evaluateGraphLocal(g);
  expect(r.diagnostics).toEqual([]);
  expect(r.curves.some(c=>c.kind==="Polyline" && c.closed && c.points[0].x===-5 && c.points[0].y===-7)).toBe(true);
  const mesh = r.meshes.find(m=>m.name==="Result")!;
  expect([0,1,2].map(i=>Math.min(...mesh.positions.map(p=>p[i])))).toEqual([-5,-7,7]);
  expect([0,1,2].map(i=>Math.max(...mesh.positions.map(p=>p[i])))).toEqual([3,-1,10]);
  g.nodes[2].params.factor = vec(2,0,1);
  expect(evaluateGraphLocal(g).diagnostics.some(d=>d.node_id==="s")).toBe(true);
});

it("does not report a non-uniformly scaled circle as a Circle",()=>{
  const g = profile(vec(2,3,1));
  g.nodes[1].kind = "curve.circle";
  g.nodes[1].params = {radius:{kind:"Float",value:2}};
  const r = evaluateGraphLocal(g);
  expect(r.diagnostics.some(d=>d.node_id==="s" && d.message.includes("non-uniform"))).toBe(true);
  expect(r.meshes.some(m=>m.name==="Result" && m.positions.length)).toBe(false);
  expect(r.curves.some(c=>c.kind==="Circle" && c.points.length)).toBe(false);
});
