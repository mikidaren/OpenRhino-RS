import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../components/BlueprintCanvas";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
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
])("keeps the saved $mode fixture but fails closed at the curve-to-extrusion edge",async({graph})=>{
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!saved.ok)throw Error("Curve fixture did not reopen");
  expect(saved.project.blueprint).toEqual(graph);
  // Recorded exact WASM partial response, not standalone coordinate math:
  // both the visible transform and the downstream extrusion fail independently.
  const message="Blueprint node wall: curve expects the curve output";
  const transformError=graph.nodes[2].kind==="transform.twist"
    ?"Blueprint node s: unsupported exact solid node transform.twist"
    :"Blueprint node s: incompatible source rect.curve for geometry";
  const evaluate=createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify({"solid.extrude":["geometry"],"transform.scale":["geometry"],"transform.twist":["geometry"]}),
    evaluate:async raw=>{
      const request=JSON.parse(raw);
      expect(request.graph).toEqual(graph);
      expect(request.outputs).toEqual([
        {node:"s",port:"geometry",body:"blueprint-preview:1"},
        {node:"wall",port:"geometry",body:"blueprint-preview:2"},
      ]);
      return JSON.stringify({ok:true,partial:true,views:[],
        diagnostics:[{...request.outputs[0],message:transformError},{...request.outputs[1],message}],
      });
    },
  });
  const result=await evaluate(saved.project.blueprint);
  expect(result).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:true,pins:[
    {node:"s",port:"geometry",status:"failed"},{node:"wall",port:"geometry",status:"failed"},
  ]},diagnostics:[
    {node_id:"s",severity:"error",message:transformError},{node_id:"wall",severity:"error",message},
  ]});
  expect(result.blueprintVisuals).toBeUndefined();
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},{documentId:"test",revision:0},()=>"never"))
    .toEqual({kind:"rejected",reason:"unavailable"});
});
