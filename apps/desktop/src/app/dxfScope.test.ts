import {it,expect} from "vitest";
import {exportSceneToDxf} from "../cad/tomoCad";
import {meshesAndCurvesToDxf} from "../core/geometry/cadIoR6";
import type {CurveData,TriMeshData} from "../types/blueprint";
const mesh:TriMeshData={id:"m",name:"panel",layer:"PANEL",positions:[[0,0,0],[12,0,0],[12,6,0]],indices:[0,1,2],normals:[],edges:[],color:[1,2,3]};
const curve:CurveData={id:"c",layer:"AXIS",kind:"Polyline",closed:false,points:[{x:0,y:0,z:0},{x:12,y:0,z:0}]};
const sceneMeshes=[mesh],sceneCurves=[curve,{...curve,id:"other",layer:"OTHER"}];
import {dxfExportIssue,dxfScope,selectedOption} from "./dxfScope";
const result={meshes:[{...mesh,id:"pm",layer:"PREVIEWM"}],curves:[{...curve,id:"pc",layer:"PREVIEWC"}]};
it("curve only and unbaked highlights never widen DXF selection",()=>{
 const selectedMeshIds=new Set(["pm"]),selectedCurveIds=new Set(["pc","c"]);
 const scope=dxfScope(sceneMeshes,sceneCurves,[],[...selectedMeshIds],[...selectedCurveIds],"auto")!;
 for(const text of [exportSceneToDxf(scope,{selectedOnly:true,selectedCurveIds,selectedMeshIds}),meshesAndCurvesToDxf(scope.meshes,scope.curves)]){
  expect(text).toContain("AXIS");
  expect.soft(text.match(/PREVIEW[MC]|PANEL|OTHER/g)).toBeNull();
 }
});
it("empty or preview-only selection never falls through to all",()=>{
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],[],"selected")).toBeNull();
 expect(dxfScope(sceneMeshes,sceneCurves,[],[result.meshes[0].id],[result.curves[0].id!],"auto")).toBeNull();
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],["c"],"auto")).toEqual({meshes:[],curves:[curve],selectedOnly:true});
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],[],"auto")).toEqual({meshes:sceneMeshes,curves:sceneCurves,selectedOnly:false});
 expect(dxfScope(sceneMeshes,sceneCurves,["m"],["m"],[],"selected")).toBeNull();
 expect(selectedOption("YeS","all")).toBe("selected");
 expect(selectedOption("typo","auto")).toBeNull();
});

it("drops stale hidden or locked IDs without widening selection or changing whole CAD exports",()=>{
 expect(dxfScope(sceneMeshes,sceneCurves,[],["m"],["c","other"],"auto",["m"],[],["other"]))
   .toEqual({meshes:[],curves:[curve],selectedOnly:true});
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],["other"],"auto",[],[],["other"])).toBeNull();
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],[],"all",[],["m"],["other"])?.curves).toHaveLength(2);
});

it("auto with no selection excludes hidden curves, not visible locked curves; explicit all remains whole",()=>{
 const args=[["c","other"],["other"]] as [string[],string[]];
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],[],"auto",["m"],[],...args))
   .toEqual({meshes:[],curves:[curve],selectedOnly:false});
 expect(dxfScope(sceneMeshes,sceneCurves,[],[],[],"all",[],[],...args)?.curves).toEqual(sceneCurves);
});

it("DXF preflight rechecks live authority and document changes after a cold load",()=>{
  expect(dxfExportIssue(false)).toBeNull();
  expect(dxfExportIssue(false,true)).toMatch(/changed/);
  for (const changed of [false,true]) expect(dxfExportIssue(true,changed)).toMatch(/Save.*B-Rep/);
});
