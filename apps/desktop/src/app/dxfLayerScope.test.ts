import {it,expect} from "vitest";
import {dxfLayerScope} from "./dxfLayerScope";
import type {CurveData} from "../types/blueprint";

it("filters by exact current layer and never assigns an unowned label",()=>{
  const c:CurveData={id:"a",kind:"Polyline",closed:false,points:[{x:0,y:0,z:0},{x:1,y:2,z:3}]};
  const text={id:"t",kind:"text" as const,insertion:c.points[0],height:.1,value:"Entry"};
  const a={...c,layer:"Roof"}, b={...c,layer:"roof",id:"b"};
  const t={...text,layer:"Roof"};
  const select=(layer:string)=>dxfLayerScope(layer,[],[a,b,c],[text,t]);
  expect(select("Roof")).toEqual({meshes:[],curves:[a],annotations:[t]});
  expect(select("Default")).toEqual({meshes:[],curves:[{...c,layer:"Default"}],annotations:[]});
  expect(select("Empty")).toBeNull();
  expect(select("")).toBeNull();
});
