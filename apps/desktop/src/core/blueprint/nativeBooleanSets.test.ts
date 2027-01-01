import {describe,expect,it} from "vitest";
import {buildCatalog} from "./catalog";
import {nativeTypedPortsCompatible} from "./nativeTypedPorts";
import {exactBlueprintPreviewRequestV2,readExactBlueprintPreviewResultV2} from "./exactBlueprintPreviewV2";
import type {PinType} from "../../types/blueprint";
const catalog=buildCatalog();
const spec=(kind:string)=>catalog.find(n=>n.kind===kind)!;
const bodyPorts=(kind:string)=>spec(kind).outputs.filter(p=>["Brep","BrepList","Geometry","GeometryList"].includes(p.pin_type)).map(p=>p.id);
const ep=(nodeKind:string,pinId:string,pinType:PinType)=>({nodeKind,pinId,pinType});
describe("native Boolean sets and ordered geometry",()=>{
  it("collects different native operand types into the existing collector list and supports both operation nodes",()=>{
    expect(spec("solid.boolean_many").inputs.map(p=>[p.id,p.pin_type])).toEqual([["geometry","Geometry"],["operation","String"]]);
    expect(spec("solid.boolean_sets").inputs.map(p=>[p.id,p.pin_type])).toEqual([["a","Geometry"],["b","Geometry"],["operation","String"]]);
    const list=ep("list.collect_geometry","list","GeometryList");
    for(const target of [ep("solid.boolean_sets","a","Geometry"),ep("solid.boolean_sets","b","Geometry"),ep("solid.boolean_many","geometry","Geometry"),ep("transform.move","geometry","Geometry"),ep("output.nurbs_brep","brep","Brep")]){
      expect(nativeTypedPortsCompatible(target,list)).toBe(true);
    }
    expect(nativeTypedPortsCompatible(ep("list.collect_geometry","g0","Geometry"),ep("nurbs.extrude","brep","Brep"))).toBe(true);
    expect(nativeTypedPortsCompatible(ep("solid.boolean_sets","b","Geometry"),ep("other","geometry","GeometryList"))).toBe(false);
  });
  it("does not request a second legacy merged collector mesh when its native list drives the Boolean",()=>{
    const nodes=[{id:"a",kind:"solid.box"},{id:"b",kind:"solid.box"},{id:"c",kind:"list.collect_geometry"},{id:"r",kind:"solid.boolean_sets"}];
    const wires=[{from_node:"a",from_pin:"geometry",to_node:"r",to_pin:"a"},{from_node:"b",from_pin:"geometry",to_node:"c",to_pin:"g0"},{from_node:"c",from_pin:"list",to_node:"r",to_pin:"b"}];
    const req=exactBlueprintPreviewRequestV2({nodes,wires},bodyPorts,.001);
    expect(req.ok&&req.value.outputs.map(p=>[p.node,p.port])).toEqual([["r","geometry"]]);
  });
  it("preserves all native result addresses for full-output atomic Bake, including split parts",()=>{
    const graph={nodes:[{id:"r",kind:"solid.boolean_sets"}],wires:[]};
    const plan=exactBlueprintPreviewRequestV2(graph,bodyPorts,.001);
    if(!plan.ok)throw Error(plan.error.message);
    const body=plan.value.outputs[0].body,members=[0,1,2].map(i=>body+":item:"+i);
    const raw=JSON.stringify({ok:true,groups:[{body,members}],views:members.map(entityId=>({entityId,display:{kind:"body",status:"ready",value:entityId}}))});
    const result=readExactBlueprintPreviewResultV2(raw,plan.value,(_id,display)=>display);
    if(!result.ok)throw Error(result.error.message);
    expect(result.value.ready).toEqual([{node:"r",port:"geometry",memberCount:3}]);
    expect(result.value.items.map(x=>x.item)).toEqual([0,1,2]);
  });
});
