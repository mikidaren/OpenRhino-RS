import { expect, it } from "vitest";
import { pinsCompatibleForWire } from "../components/BlueprintCanvas";
import { replayCurveFlow, worldCurve, bounds } from "./fixtures/nativeCurveFlowReplay";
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
    for (const kind of ["transform.twist","solid.box"]) {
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

it.each(["axis","z","mesh"] as const)("keeps the saved Rotate %s graph and previews its actual native source type",async(mode)=>{
  const graph=profile();
  if(mode==="z")graph.nodes[2]=node("rot","transform.rotate_z",{center:vec(1,2,0),angle_deg:{kind:"Float",value:90}});
  if(mode==="mesh"){graph.nodes[1].kind="solid.box";graph.wires[2].from_pin="geometry";}
  const saved=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:graph.name,blueprint:graph}));
  if(!saved.ok)throw Error("Curve fixture did not reopen");
  expect(saved.project.blueprint).toEqual(graph);
  const replay=replayCurveFlow(`rotate-${mode}`),result=await replay.evaluate(saved.project.blueprint);
  expect(replay.attempts()).toBe(1);
  expect(result.curves).toEqual([]);
  expect(result.exactBlueprint?.complete).toBe(true);
  expect(result.meshes).toHaveLength(1);
  expect(result.meshes[0].positions).toHaveLength(24);
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  const lease={documentId:"test",revision:0};
  const bake=(target:Parameters<typeof prepareExactBlueprintBakeV2>[2])=>prepareExactBlueprintBakeV2(receipt,receipt,target,lease,()=>"native-body");
  if(mode==="mesh"){
    expect(result.blueprintVisuals).toBeUndefined();
    expect(result.diagnostics).toEqual([{node_id:"wall",severity:"error",message:"Blueprint node wall: curve expects the curve output"}]);
    expect(receipt.pins).toEqual([{node:"rot",port:"geometry",status:"ready"},{node:"wall",port:"geometry",status:"failed"}]);
    expect(bounds(result.meshes[0].positions)).toEqual([[2,4],[-1,3],[-1,1]]);
    expect(bake({kind:"all"})).toEqual({kind:"rejected",reason:"unavailable"});
    expect(bake({kind:"node",node:"wall"})).toEqual({kind:"rejected",reason:"unavailable"});
    expect(bake({kind:"node",node:"rot"})).toMatchObject({kind:"ready",request:{outputs:[{node:"rot",port:"geometry",body:"native-body"}]}});
  }else{
    expect(result.diagnostics).toEqual([]);
    expect(result.blueprintVisuals).toMatchObject([{node:"rot",port:"geometry",kind:"curve"}]);
    expect(worldCurve(result.blueprintVisuals?.[0])).toEqual([[4,-1,0],[4,3,0],[2,3,0],[2,-1,0],[4,-1,0]]);
    expect(bounds(result.meshes[0].positions)).toEqual([[2,4],[-1,3],[0,3]]);
    expect(receipt.pins).toEqual([{node:"wall",port:"geometry",status:"ready"}]);
    expect(bake({kind:"node",node:"rot"})).toEqual({kind:"rejected",reason:"empty"});
    expect(bake({kind:"all"})).toMatchObject({kind:"ready",request:{outputs:[{node:"wall",port:"geometry",body:"native-body"}]}});
  }
});
