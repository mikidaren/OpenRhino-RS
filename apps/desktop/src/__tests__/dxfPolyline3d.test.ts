import {it,expect} from "vitest";
import {parseDxfText,cadDocumentToScene,exportSceneToDxf} from "../cad/tomoCad";
import {meshesAndCurvesToDxf,parseDxf} from "../core/geometry/cadIoR6";
import type {CurveData} from "../types/blueprint";
const seam:CurveData={kind:"Polyline",id:"joint",layer:"Panel-Joint",closed:false,
  points:[{x:-4.123456782,y:1,z:7.27},{x:3,y:2,z:7.2699999},{x:7,y:2,z:7.2699998}]};
const scene={curves:[seam],meshes:[]};
it("labels unscaled exports in metres and respects explicit unit choices",()=>{
  expect(parseDxfText(exportSceneToDxf(scene)).insunits).toBe(6);
  expect(parseDxfText(meshesAndCurvesToDxf([],scene.curves)).insunits).toBe(6);
  expect(parseDxfText(exportSceneToDxf(scene,{insunits:0})).insunits).toBe(0);
  expect(parseDxfText(exportSceneToDxf(scene,{unitScale:2})).insunits).toBe(0);
  const mm=exportSceneToDxf(scene,{unitScale:1000,insunits:4});
  const loaded=cadDocumentToScene(parseDxfText(mm)).curves[0];
  seam.points.forEach((p,i)=>expect(loaded.points[i].z).toBeCloseTo(p.z,12));
});
it.each([false,true])("encodes XYZ vertex flags, closure=%s and full precision in both writers",closed=>{
  const curves=[{...seam,closed}];
  for(const text of [exportSceneToDxf({curves,meshes:[]}),meshesAndCurvesToDxf([],curves)]){
    expect(text).toContain("\n70\n"+(closed?9:8)+"\n0\nVERTEX");
    expect(text.match(/\n70\n32\n/g)).toHaveLength(3);
    for(const c of [parseDxf(text).curves[0],cadDocumentToScene(parseDxfText(text)).curves[0]]){
      expect(c.closed).toBe(closed);
      expect(c.layer).toBe(seam.layer);
      expect(c.points.slice(0,3)).toEqual(seam.points);
    }
  }
});
