import {expect,it} from "vitest";
import {exportSceneToDxf} from "../cad/tomoCad";
import type {CurveData} from "../types/blueprint";

it("selected DXF does not disclose unrelated layer names in TABLES; whole document still includes unused layers",()=>{
  const curve:CurveData={id:"c",layer:"Axis",kind:"Polyline",closed:false,points:[{x:0,y:0,z:0},{x:12,y:0,z:0}]};
  const doc={curves:[curve],meshes:[],layers:[{name:"Axis",color:[0,255,0]},{name:"PrivateUnused"},{name:"PrivateHidden",visible:false}]};
  const text=exportSceneToDxf(doc,{selectedOnly:true,selectedCurveIds:new Set(["c"])});
  expect(text).toContain("Axis");
  expect(text).not.toContain("Private");
  const all=exportSceneToDxf(doc,{selectedOnly:false});
  expect(all).toContain("PrivateHidden");
  expect(all).toContain("PrivateUnused");
});
