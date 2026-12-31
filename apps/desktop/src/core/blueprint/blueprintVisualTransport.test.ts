import {expect,it,vi} from "vitest";
import type {BlueprintGraph} from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {prepareExactBlueprintBakeV2} from "./exactBlueprintBakeV2";
const node=(id:string,kind:string)=>({id,kind,position:[0,0] as [number,number],params:{}});
const vector={x:0,y:0,z:5},world={x:3,y:4,z:5};
const source:BlueprintGraph={version:"1",name:"visual-only",description:"",nodes:[node("pt","math.make_vec3"),node("line","curve.line"),node("display","vector.display")],wires:[]};
const displays:Record<string,unknown>={pt:{kind:"point",status:"ready",point:world},line:{kind:"curve",status:"ready",representation:"line",placement:{origin:world,x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[[0,0,0],[0,0,5]]},display:{kind:"blueprint_vectors",status:"ready",arrows:[{base:world,vector}]}};
// Protocol-validator fixture only: native production coordinates and no-write
// behavior are independently exercised by blueprint_visual_preview_v2.rs.
function fixture(){const evaluate=vi.fn(async(raw:string)=>{const {outputs}=JSON.parse(raw);return JSON.stringify({ok:true,views:outputs.map((p:{node:string;body:string})=>({entityId:p.body,display:displays[p.node]}))});});return {evaluate,run:createExactBlueprintEvaluatorV2({catalog:async()=>"{}",evaluate})};}
it("projects typed point, native curve and arrow receipts without a CAD mesh/curve or Bake target",async()=>{
  const {evaluate,run}=fixture();const result=await run(source);
  expect(JSON.parse(evaluate.mock.calls[0][0]).outputs.map((p:{node:string;port:string})=>[p.node,p.port])).toEqual([["pt","vec"],["line","curve"],["display","display"]]);
  expect(result.blueprintVisuals?.map(v=>v.kind)).toEqual(["points","curve","vectors"]);
  expect(result.blueprintVisuals?.[0]).toMatchObject({node:"pt",points:[world]});
  expect(result.blueprintVisuals?.[1]).toMatchObject({node:"line",origin:world,positions:[[0,0,0],[0,0,5]]});
  expect(result.blueprintVisuals?.[2]).toMatchObject({node:"display",arrows:[{base:world,vector}]});
  expect(result).toMatchObject({meshes:[],curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
  const publication={graph:source,evaluationRevision:1,complete:result.exactBlueprint!.complete,pins:result.exactBlueprint!.pins};
  expect(prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"existing",revision:0},()=>"authored")).toEqual({kind:"rejected",reason:"empty"});
});
it("keeps preview-hidden and vector-display-internal source points out of the read request",async()=>{
  const {evaluate,run}=fixture();const graph={...source,nodes:[{...source.nodes[0],preview:false},source.nodes[1],source.nodes[2]],wires:[{id:"curve-preview",from_node:"pt",from_pin:"vec",to_node:"display",to_pin:"base"}]};
  const result=await run(graph);expect(result.blueprintVisuals?.map(v=>v.node)).toEqual(["line","display"]);expect(JSON.parse(evaluate.mock.calls[0][0]).outputs.map((p:{node:string})=>p.node)).toEqual(["line","display"]);
});
it("does not accept a visual receipt for a real body output (or bypass missing/invalid replies)",async()=>{
  const graph={...source,nodes:[node("box","solid.box")]};
  const result=await createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),evaluate:async raw=>JSON.stringify({ok:true,views:[{entityId:JSON.parse(raw).outputs[0].body,display:displays.display}]})})(graph);
  expect(result.exactBlueprint).toMatchObject({complete:false,pins:[]});expect(result.blueprintVisuals).toBeUndefined();
});
