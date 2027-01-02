import {describe,expect,it} from "vitest";
import {buildCatalog} from "./catalog";
import {nativeTypedPortsCompatible} from "./nativeTypedPorts";
import type {PinType} from "../../types/blueprint";
const ep=(nodeKind:string,pinId:string,pinType:PinType)=>({nodeKind,pinId,pinType});
describe("Native Join/Sew and CreateSolid",()=>{
  it("has one component with explicit closed-shell option and reuses existing Cap",()=>{
    const cat=buildCatalog();
    const join=cat.find(c=>c.kind==="solid.join_sheets")!;
    expect(join.inputs.map(p=>[p.id,p.pin_type])).toEqual([["geometry","Geometry"],["require_closed","Bool"]]);
    expect(join.inputs[1].default_value).toEqual({kind:"Bool",value:false});
    expect(join.outputs.map(p=>[p.id,p.pin_type])).toEqual([["geometry","Geometry"]]);
    expect(cat.filter(c=>c.kind==="solid.cap_holes")).toHaveLength(1);
  });
  it("connects ordered native sheet lists and forwards result to native document sink without coercing unknown lists",()=>{
    const join=ep("solid.join_sheets","geometry","Geometry");
    expect(nativeTypedPortsCompatible(join,ep("list.collect_geometry","list","GeometryList"))).toBe(true);
    expect(nativeTypedPortsCompatible(join,ep("list.array_2d","list","GeometryList"))).toBe(true);
    expect(nativeTypedPortsCompatible(join,ep("panel.diagrid_brep","glass_brep","BrepList"))).toBe(true);
    expect(nativeTypedPortsCompatible(join,ep("other","list","GeometryList"))).toBe(false);
    expect(nativeTypedPortsCompatible(ep("output.nurbs_brep","brep","Brep"),join)).toBe(true);
  });
});
