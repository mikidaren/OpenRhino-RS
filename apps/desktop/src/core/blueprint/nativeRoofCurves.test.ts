import {describe,it,expect} from "vitest";
import {buildCatalog} from "./catalog";
import {roofCurveInputs,roofCurveMode,roofCurveModeChoices} from "./roofCurveModes";
import {supportedBlueprintVisualPorts,nativeBlueprintCurveLineage} from "./blueprintVisualPorts";
import {blueprintNodeHelp,blueprintPinLabel} from "./blueprintComponentHelp";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {isLengthField} from "./lengthDraft";
import type {NodeInstance,PinValue,BlueprintGraph} from "../../types/blueprint";
const n=(kind:string,params:Record<string,PinValue>={}):NodeInstance=>({id:"roof",kind,params,position:[0,0],label:null});
const mode=(value:string):PinValue=>({kind:"String",value});
const float=(value:number):PinValue=>({kind:"Float",value});
const catalog=buildCatalog();
const spec=(kind:string)=>catalog.find(s=>s.kind===kind)!;
const pins=(node:NodeInstance,connected?:ReadonlySet<string>)=>roofCurveInputs(spec(node.kind).inputs,node,connected).map(p=>p.id);
describe("native roof authoring modes",()=>{
 it("keeps both former catenary schemas while displaying only actual inputs",()=>{
  const web=n("curve.catenary",{sag:float(2)});const rust=n("curve.catenary",{length:float(12)});
  expect(roofCurveMode(web)).toBe("legacy_sag");expect(pins(web)).toEqual(["mode","from","to","sag","samples"]);
  expect(roofCurveMode(rust)).toBe("length");expect(pins(rust)).toEqual(["mode","origin","end","length","count"]);
  const fresh=n("curve.catenary",Object.fromEntries(spec("curve.catenary").inputs.filter(p=>p.default_value).map(p=>[p.id,p.default_value!])));
  expect(roofCurveMode(fresh)).toBe("sag");expect(pins(fresh)).toEqual(["mode","from","to","sag","samples"]);
  expect(roofCurveMode(n("curve.catenary"),new Set(["sag"]))).toBe("legacy_sag");
  expect(pins(n("curve.catenary",{mode:mode("sag")}),new Set(["length"]))).toContain("length");
 });
 it("keeps old focus/XY inputs and the new conic spans, without unused sampling controls",()=>{
  expect(pins(n("curve.parabola",{mode:mode("span")}))).toEqual(["mode","center","axis","up","span","height"]);
  const focus=n("curve.parabola",{length:float(5)});expect(roofCurveMode(focus)).toBe("focus");expect(pins(focus)).toEqual(["mode","center","origin","length"]);
  expect(roofCurveInputs(spec(focus.kind).inputs,focus).find(p=>p.id==="center")?.default_value).toEqual({kind:"Vec3",value:{x:0,y:0,z:2}});
  expect(pins(n("curve.hyperbola",{mode:mode("axes")}))).toEqual(["mode","center","axis","up","a","b","extent"]);
  expect(pins(n("curve.hyperbola",{radius:float(3)}))).toEqual(["mode","center","radius","height","length"]);
  expect(roofCurveModeChoices("curve.hyperbola")).toContain("legacy_axes");
 });
 it("retains connected legacy aliases, exposes a mode choice for mixed schemas, and does not guess wired mode",()=>{
   const mixed=n("curve.catenary",{length:float(12),sag:float(2)});expect(roofCurveMode(mixed)).toBe("");expect(pins(mixed)).toContain("sag");expect(pins(mixed)).toContain("length");
   const wired=n("curve.catenary",{mode:mode("sag")});expect(pins(wired,new Set(["mode"]))).toEqual(spec(wired.kind).inputs.map(p=>p.id));
 });
 it("certified roof Curve ports preview through native transforms and give language-specific directions",()=>{
   for(const kind of ["curve.catenary","curve.parabola","curve.hyperbola"]){
      const node=n(kind);const graph:BlueprintGraph={version:"1",name:"roof",description:"",nodes:[node,{...n("transform.move"),id:"move"}],wires:[{id:"w",from_node:"roof",from_pin:"curve",to_node:"move",to_pin:"geometry"}]};
      expect(supportedBlueprintVisualPorts(kind)).toEqual(["curve"]);expect(nativeBlueprintCurveLineage(graph)("move","geometry")).toBe(true);
      const bodyPorts=(k:string)=>k==="transform.move"?["geometry"]:[]; // genuine native transform declaration
      const request=exactBlueprintPreviewRequestV2(graph,bodyPorts,0.001,undefined,undefined,supportedBlueprintVisualPorts);
      expect(request.ok).toBe(true);if(request.ok)expect(request.value.outputs.map(p=>[p.node,p.port])).toEqual([["move","geometry"]]);
      const direct=exactBlueprintPreviewRequestV2({...graph,nodes:[node],wires:[]},bodyPorts,0.001,undefined,undefined,supportedBlueprintVisualPorts);
      expect(direct.ok).toBe(true);if(direct.ok)expect(direct.value.outputs.map(p=>[p.node,p.port])).toEqual([["roof","curve"]]);
      const zh=blueprintNodeHelp(spec(kind),"zh-CN");expect(zh.steps.join(" ")).toContain("原生");expect(zh.steps.length).toBeGreaterThan(2);
      expect(blueprintPinLabel(spec(kind).inputs[0],"zh-CN",kind)).toBe("模式");
   }
   expect(isLengthField("curve.catenary","sag")).toBe(true);expect(isLengthField("curve.hyperbola","extent")).toBe(false);expect(isLengthField("curve.hyperbola","length")).toBe(false);
 });
});
