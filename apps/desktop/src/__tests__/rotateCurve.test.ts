import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../components/BlueprintCanvas";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { prepareExactBlueprintBakeV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { rotateCurve } from "../rhino/translateCurves";
import type { BlueprintGraph, CurveData, NodeInstance, PinValue } from "../types/blueprint";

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

it("native ordinary Rotate preserves closed curve metadata and uses the authored non-origin pivot",()=>{
  const source:CurveData={id:"legacy",kind:"Rectangle",closed:true,
    points:[{x:-2,y:-1,z:7},{x:2,y:-1,z:7},{x:2,y:1,z:7},{x:-2,y:1,z:7}]};
  const before=structuredClone(source);
  const rotated=rotateCurve(source,[1,2,0],90);
  expect(rotated).toMatchObject({id:"legacy",kind:"Rectangle",closed:true});
  for(const [index,[x,y]] of [[4,-1],[4,3],[2,3],[2,-1]].entries()){
    expect(rotated.points[index].x).toBeCloseTo(x,12);
    expect(rotated.points[index].y).toBeCloseTo(y,12);
    expect(rotated.points[index].z).toBe(7);
  }
  expect(source).toEqual(before);
});

it("admits a single Curve through Rotate Z about its own center pin, never a mesh as Curve",()=>{
  const z = {...geometry,nodeKind:"transform.rotate_z"};
  const curve = {nodeKind:"curve.rectangle",pinType:"Curve",pinId:"curve"} as const;
  expect(pinsCompatibleForWire(curve,z)).toBe(true);
  expect(pinsCompatibleForWire(z,{...curve,nodeKind:"solid.extrude"})).toBe(true);
  expect(pinsCompatibleForWire({...curve,pinType:"CurveList"},z)).toBe(false);
  expect(pinsCompatibleForWire({...z,pinId:"center"},curve)).toBe(false);
});

// Native WASM receipt for the genuine rotated Box, not a Curve surrogate.
const rotatedBoxDisplay={
  kind:"body",
  status:"ready",
  placement:{"normal":{"x":0,"y":0,"z":1},"origin":{"x":4,"y":-1,"z":-1},"x_axis":{"x":0,"y":1,"z":0},"y_axis":{"x":-1,"y":0,"z":0}},
  positions:[[0,0,0],[0,2,0],[4,2,0],[4,0,0],[0,0,2],[4,0,2],[4,2,2],[0,2,2],[0,0,0],[4,0,0],[4,0,2],[0,0,2],[0,2,0],[0,2,2],[4,2,2],[4,2,0],[0,0,0],[0,0,2],[0,2,2],[0,2,0],[4,0,0],[4,2,0],[4,2,2],[4,0,2]],
  normals:[[0,0,-1],[0,0,-1],[0,0,-1],[0,0,-1],[0,0,1],[0,0,1],[0,0,1],[0,0,1],[0,-1,0],[0,-1,0],[0,-1,0],[0,-1,0],[0,1,0],[0,1,0],[0,1,0],[0,1,0],[-1,0,0],[-1,0,0],[-1,0,0],[-1,0,0],[1,0,0],[1,0,0],[1,0,0],[1,0,0]],
  indices:[3,0,1,1,2,3,7,4,5,5,6,7,11,8,9,9,10,11,15,12,13,13,14,15,19,16,17,17,18,19,23,20,21,21,22,23],
  edges:[[0,0,0],[0,2,0],[0,2,0],[4,2,0],[4,0,0],[4,2,0],[0,0,0],[4,0,0],[0,0,2],[4,0,2],[4,0,2],[4,2,2],[0,2,2],[4,2,2],[0,0,2],[0,2,2],[4,0,0],[4,0,2],[0,0,0],[0,0,2],[0,2,0],[0,2,2],[4,2,0],[4,2,2]],
  triangleFaceIds:["f0","f0","f1","f1","f2","f2","f3","f3","f4","f4","f5","f5"],
  edgeSegmentIds:["e0","e1","e2","e3","e4","e5","e6","e7","e8","e9","e10","e11"],
};

it.each(["axis","z","mesh"] as const)("keeps the saved Rotate %s graph but does not reinterpret geometry as a curve",async(mode)=>{
  const graph=profile();
  if(mode==="z")graph.nodes[2]=node("rot","transform.rotate_z",{center:vec(1,2,0),angle_deg:{kind:"Float",value:90}});
  if(mode==="mesh"){graph.nodes[1].kind="solid.box";graph.wires[2].from_pin="geometry";}
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!saved.ok)throw Error("Curve fixture did not reopen");
  expect(saved.project.blueprint).toEqual(graph);
  // Verified on the exact WASM endpoint: the curve-preview sink adds the
  // transformed source address. A valid rotated body remains visible while
  // the incompatible downstream Curve input is isolated as a failed pin.
  const message="Blueprint node wall: curve expects the curve output";
  const rotationError="Blueprint node rot: incompatible source rect.curve for geometry";
  const evaluate=createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify({"solid.box":["geometry"],"solid.extrude":["geometry"],
      "transform.rotate_axis":["geometry"],"transform.rotate_z":["geometry"]}),
    evaluate:async raw=>{
      const request=JSON.parse(raw);
      expect(request.graph).toEqual(graph);
      expect(request.outputs).toEqual([
        {node:"rot",port:"geometry",body:"blueprint-preview:1"},
        {node:"wall",port:"geometry",body:"blueprint-preview:2"},
      ]);
      return JSON.stringify({ok:true,partial:true,
        views:mode==="mesh"?[{entityId:request.outputs[0].body,display:rotatedBoxDisplay}]:[],
        diagnostics:[...(mode==="mesh"?[]:[{...request.outputs[0],message:rotationError}]),
          {...request.outputs[1],message}],
      });
    },
  });
  const result=await evaluate(saved.project.blueprint);
  expect(result.curves).toEqual([]);
  expect(result.blueprintVisuals).toBeUndefined();
  expect(result.diagnostics).toEqual([
    ...(mode==="mesh"?[]:[{node_id:"rot",severity:"error",message:rotationError}]),
    {node_id:"wall",severity:"error",message},
  ]);
  expect(result.exactBlueprint?.complete).toBe(true);
  expect(result.exactBlueprint?.pins).toEqual(mode==="mesh"?[
    {node:"rot",port:"geometry",status:"ready"},{node:"wall",port:"geometry",status:"failed"},
  ]:[
    {node:"rot",port:"geometry",status:"failed"},{node:"wall",port:"geometry",status:"failed"},
  ]);
  expect(result.meshes).toHaveLength(mode==="mesh"?1:0);
  if(mode==="mesh"){
    expect(result.meshes[0].positions).toHaveLength(24);
    expect(result.meshes[0].positions).toContainEqual([4,-1,-1]);
  }
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  const lease={documentId:"test",revision:0};
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},lease,()=>"never"))
    .toEqual({kind:"rejected",reason:"unavailable"});
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"node",node:"wall"},lease,()=>"never"))
    .toEqual({kind:"rejected",reason:"unavailable"});
  if(mode==="mesh")expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"node",node:"rot"},lease,()=>"rotated-body"))
    .toMatchObject({kind:"ready",request:{outputs:[{node:"rot",port:"geometry",body:"rotated-body"}]}});
});
