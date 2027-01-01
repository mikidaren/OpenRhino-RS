import {expect,it} from "vitest";
import type {BlueprintGraph} from "../../types/blueprint";
import {buildCatalog} from "./catalog";
import {blueprintNodeHelp,blueprintPinHelp,blueprintPinLabel} from "./blueprintComponentHelp";
import {nativeBlueprintCurveLineage,supportedBlueprintVisualPorts} from "./blueprintVisualPorts";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {parseLengthDraft,isLengthField} from "./lengthDraft";
import {blueprintVisibleInputs} from "./blueprintVisibleInputs";
import {serializeStandaloneBlueprint} from "./standaloneBlueprintFile";
import {deserializeTomo3DProject} from "../projectIO";
import {pinsCompatibleForWire} from "../../components/BlueprintCanvas";
const node=(id:string,kind:string)=>({id,kind,position:[0,0] as [number,number],params:{}});
const wire=(from_node:string,from_pin:string,to_node:string,to_pin:string)=>({id:from_node+to_node+to_pin,from_node,from_pin,to_node,to_pin});
const graph:BlueprintGraph={version:"1",name:"Rounded L",description:"",
  nodes:[{...node("source","curve.polyline"),params:{points_json:{kind:"String",value:"[[0,0,0],[4,0,0],[4,3,0]]"},closed:{kind:"Bool",value:false}}},node("fillet","curve.fillet_corners")],
  wires:[wire("source","curve","fillet","curve")]};
const catalog=buildCatalog(),spec=(kind:string)=>catalog.find(n=>n.kind===kind)!;
it("uses the certified curve and radius contract rather than shrinking the radius to fit",()=>{
  const fillet=spec("curve.fillet_corners");
  expect(fillet.inputs.map(p=>[p.id,p.pin_type])).toEqual([["curve","Curve"],["radius","Float"],["samples","Int"]]);
  expect(fillet.inputs[1].default_value).toEqual({kind:"Float",value:.5});
  expect(fillet.outputs.map(p=>[p.id,p.pin_type])).toEqual([["curve","Curve"]]);
  expect(blueprintNodeHelp(fillet,"zh-CN").steps.join(" ")).toContain("不自动缩小");
  expect(blueprintNodeHelp(fillet,"en").steps.join(" ")).toContain("rational circular arcs");
  expect(blueprintPinHelp(fillet.inputs[1],"zh-CN",false,fillet.kind).rows).toContainEqual({label:"单位",value:"米（m）"});
  expect(isLengthField(fillet.kind,"radius")).toBe(true);
  expect(parseLengthDraft("500mm")).toBe(.5);
});
it("plans a native Fillet curve directly and through Move, with Divide and open Extrude compatible",()=>{
  expect(supportedBlueprintVisualPorts("curve.fillet_corners")).toEqual(["curve"]);
  const direct=exactBlueprintPreviewRequestV2(graph,()=>[],.001,undefined,undefined,supportedBlueprintVisualPorts);
  expect(direct.ok&&direct.value.outputs.map(p=>[p.node,p.port])).toEqual([["fillet","curve"]]);
  const moved={...graph,nodes:[...graph.nodes,node("move","transform.move")],wires:[...graph.wires,wire("fillet","curve","move","geometry")]};
  expect(nativeBlueprintCurveLineage(moved)("move","geometry")).toBe(true);
  const out={nodeKind:"curve.fillet_corners",pinId:"curve",pinType:"Curve" as const};
  for(const kind of ["list.curve_divide","solid.extrude"]){
    const input=spec(kind).inputs.find(p=>p.id==="curve")!;
    expect(pinsCompatibleForWire(out,{nodeKind:kind,pinId:input.id,pinType:input.pin_type})).toBe(true);
  }
});

it("preserves old sample parameters and incoming wires through .orbp, exposing the obsolete pin only on the connected historical graph",()=>{
  const fillet=spec("curve.fillet_corners");
  const old:BlueprintGraph={...graph,nodes:[graph.nodes[0],{...node("fillet","curve.fillet_corners"),params:{radius:{kind:"Float",value:1},samples:{kind:"Int",value:8}}},
    {...node("legacy","input.int_slider"),params:{value:{kind:"Int",value:1000}}}],
    wires:[...graph.wires,wire("legacy","value","fillet","samples")]};
  const saved=serializeStandaloneBlueprint(old,[]), reopened=deserializeTomo3DProject(saved);
  expect(reopened.ok).toBe(true);if(!reopened.ok||!reopened.project.blueprint)throw Error("Could not reopen saved graph");
  const current=reopened.project.blueprint;
  expect(current).toEqual(old);expect(serializeStandaloneBlueprint(current,[])).toEqual(saved);
  const existing=current.nodes.find(n=>n.id==="fillet")!;
  const connections=new Set(current.wires.filter(w=>w.to_node===existing.id).map(w=>w.to_pin));
  expect(blueprintVisibleInputs(fillet.inputs,graph.nodes[1]).map(p=>p.id)).toEqual(["curve","radius"]);
  expect(blueprintVisibleInputs(fillet.inputs,existing,new Set(["curve"])).map(p=>p.id)).toEqual(["curve","radius"]);
  const shown=blueprintVisibleInputs(fillet.inputs,existing,connections);
  expect(shown.map(p=>p.id)).toEqual(["curve","radius","samples"]);
  expect(blueprintPinLabel(shown[2],"zh-CN",fillet.kind)).toContain("仅兼容");
  expect(blueprintPinHelp(shown[2],"en",true,fillet.kind).steps.join(" ")).toContain("does not control");
  expect(isLengthField(fillet.kind,"samples")).toBe(false);
  const planned=exactBlueprintPreviewRequestV2(current,()=>[],.001,undefined,undefined,supportedBlueprintVisualPorts);
  expect(planned.ok&&planned.value.outputs.map(p=>[p.node,p.port])).toEqual([["fillet","curve"]]);
});
