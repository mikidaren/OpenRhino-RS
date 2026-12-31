import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../components/BlueprintCanvas";
import { replayCurveFlow, worldCurve, bounds } from "./fixtures/nativeCurveFlowReplay";
import { prepareExactBlueprintBakeV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { scaleCurve, unsupportedScale2D } from "../rhino/translateCurves";
import { transformCurveLocal } from "../rhino/arch";
import type { BlueprintGraph, CurveData, NodeInstance, PinValue } from "../types/blueprint";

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

const points=[{x:-2,y:-1,z:7},{x:2,y:-1,z:7},{x:2,y:1,z:7},{x:-2,y:1,z:7}];
it("the standalone ordinary scale preserves a closed curve and uses its authored pivot",()=>{
  const source:CurveData={id:"rect",kind:"Rectangle",closed:true,points:structuredClone(points)};
  const result=scaleCurve(source,[1,2,7],2);
  expect(result).toMatchObject({id:"rect",kind:"Rectangle",closed:true});
  expect(result.points).toEqual([{x:-5,y:-4,z:7},{x:3,y:-4,z:7},{x:3,y:0,z:7},{x:-5,y:0,z:7}]);
  expect(source.points).toEqual(points);
});

it("the standalone per-axis point transform retains elevation and the ordinary 2D gate excludes a Circle",()=>{
  const source:CurveData={id:"polyline",kind:"Polyline",closed:true,points:structuredClone(points)};
  const result=transformCurveLocal(source,{pivot:[1,2,0],scale:[2,3,1]});
  expect(result.points).toEqual([{x:-5,y:-7,z:7},{x:3,y:-7,z:7},{x:3,y:-1,z:7},{x:-5,y:-1,z:7}]);
  expect(unsupportedScale2D([source],new Set(["polyline"]))).toBe(false);
  expect(unsupportedScale2D([{...source,kind:"Circle"}],new Set(["polyline"]))).toBe(true);
});

const elevated=profile(vec(2,3,1));
elevated.nodes[1].kind="curve.polyline";
elevated.nodes[1].params={
  points_json:{kind:"String",value:"[[-2,-1,7],[2,-1,7],[2,1,7],[-2,1,7]]"},
  closed:{kind:"Bool",value:true},
};
const circle=profile(vec(2,3,1));
circle.nodes[1].kind="curve.circle";
circle.nodes[1].params={radius:{kind:"Float",value:2}};

it.each([
  {mode:"uniform vector",graph:profile(vec(2,2,2))},
  {mode:"uniform scalar",graph:profile({kind:"Float",value:2})},
  {mode:"non-uniform rectangle",graph:profile(vec(2,2,1))},
  {mode:"collapsed",graph:profile(vec(0,0,0))},
  {mode:"twisted",graph:profile(vec(1,1,1),"transform.twist")},
  {mode:"elevated polyline",graph:elevated},
  {mode:"collapsed elevated polyline",graph:{...elevated,nodes:elevated.nodes.map(n=>n.id==="s"?
      {...n,params:{...n.params,factor:vec(2,0,1)}}:n)}},
  {mode:"non-uniform circle",graph:circle},
] as const)("keeps the saved $mode fixture and publishes the actual native result",async({graph,mode})=>{
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!saved.ok)throw Error("Curve fixture did not reopen");
  expect(saved.project.blueprint).toEqual(graph);
  const replay=replayCurveFlow(`scale-${mode}`),result=await replay.evaluate(saved.project.blueprint);
  expect(replay.attempts()).toBe(1);
  expect(result.curves).toEqual([]);
  expect(result.exactBlueprint?.complete).toBe(true);
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  const lease={documentId:"test",revision:0};
  const bake=(target:Parameters<typeof prepareExactBlueprintBakeV2>[2])=>prepareExactBlueprintBakeV2(receipt,receipt,target,lease,()=>"native-body");
  if(mode==="twisted"||mode.startsWith("collapsed")){
    const collapsed="unsupported geometry for exact batch curve transform: scale requires positive finite factors";
    expect(result.diagnostics).toEqual(mode==="twisted"?[
      {node_id:"s",severity:"error",message:"Blueprint node s: unsupported exact solid node transform.twist"},
      {node_id:"wall",severity:"error",message:"Blueprint node wall: curve expects the curve output"},
    ]:[{node_id:"s",severity:"error",message:collapsed},{node_id:"wall",severity:"error",message:collapsed}]);
    expect(result.meshes).toEqual([]);
    expect(result.blueprintVisuals).toBeUndefined();
    expect(receipt.pins).toEqual(mode==="twisted"?[
      {node:"s",port:"geometry",status:"failed"},{node:"wall",port:"geometry",status:"failed"},
    ]:[{node:"wall",port:"geometry",status:"failed"}]);
    expect(bake({kind:"all"})).toEqual({kind:"rejected",reason:"unavailable"});
  }else if(mode==="non-uniform circle"){
    expect(result.diagnostics).toEqual([{node_id:"wall",severity:"error",message:"Blueprint node wall: capped extrusion needs a certified closed native circle or planar line chain; turn Cap off for an open sheet"}]);
    expect(result.meshes).toEqual([]);
    expect(result.blueprintVisuals).toMatchObject([{node:"s",port:"geometry",kind:"curve"}]);
    const points=worldCurve(result.blueprintVisuals?.[0]);
    expect(points).toHaveLength(129);
    expect(bounds(points)).toEqual([[-5,3],[-10,2],[0,0]]);
    expect(receipt.pins).toEqual([{node:"wall",port:"geometry",status:"failed"}]);
    expect(bake({kind:"all"})).toEqual({kind:"rejected",reason:"unavailable"});
    expect(bake({kind:"node",node:"s"})).toEqual({kind:"rejected",reason:"empty"});
  }else{
    const elevated=mode==="elevated polyline",y0=elevated?-7:-4,y1=elevated?-1:0,z=elevated?7:0;
    expect(result.diagnostics).toEqual([]);
    expect(result.blueprintVisuals).toMatchObject([{node:"s",port:"geometry",kind:"curve"}]);
    expect(worldCurve(result.blueprintVisuals?.[0])).toEqual([[-5,y0,z],[3,y0,z],[3,y1,z],[-5,y1,z],[-5,y0,z]]);
    expect(result.meshes).toHaveLength(1);
    expect(result.meshes[0].positions).toHaveLength(24);
    expect(bounds(result.meshes[0].positions)).toEqual([[-5,3],[y0,y1],[z,z+3]]);
    expect(receipt.pins).toEqual([{node:"wall",port:"geometry",status:"ready"}]);
    expect(bake({kind:"node",node:"s"})).toEqual({kind:"rejected",reason:"empty"});
    expect(bake({kind:"all"})).toMatchObject({kind:"ready",request:{outputs:[{node:"wall",port:"geometry",body:"native-body"}]}});
  }
});
