import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText, exportSceneToDxf } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const dxf = [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"TEXT",8,"标注",10,500,20,450,30,100,40,250,1,"入口 Entry",
  0,"MTEXT",8,"标注",10,3000,20,500,30,0,40,200,1,"门厅 Foyer",
  0,"POINT",8,"DATUM",10,6000,20,3000,30,450,
  0,"ENDSEC",0,"EOF","",
].join("\n");

it("keeps bilingual labels and point markers through strict Save and Open", () => {
  const {annotations} = cadDocumentToScene(parseDxfText(dxf));
  const opened = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({annotations}));
  if (!opened.ok) throw Error(opened.error);
  expect(opened.project.annotations).toMatchObject([
    {kind:"text",layer:"标注",value:"入口 Entry",insertion:{x:.5,y:.45,z:.1},height:.25},
    {kind:"text",layer:"标注",value:"门厅 Foyer",insertion:{x:3,y:.5,z:0},height:.2},
    {kind:"dot",layer:"DATUM",position:{x:6,y:3,z:.45}},
  ]);
});

it("exports native labels and markers at their authored coordinates in mm", () => {
  const {annotations} = cadDocumentToScene(parseDxfText(dxf));
  const out = exportSceneToDxf({curves:[],meshes:[],annotations},{unitScale:1000});
  expect(parseDxfText(out).entities).toMatchObject([
    {kind:"TEXT",layer:"标注",text:"入口 Entry",position:[500,450,100],height:250},
    {kind:"TEXT",layer:"标注",text:"门厅 Foyer",position:[3000,500,0],height:200},
    {kind:"POINT",layer:"DATUM",position:[6000,3000,450]},
  ]);
});

it("keeps paragraphs in a single MTEXT record and excludes labels from selection-only exports", () => {
  const annotations = [{id:"label", kind:"text" as const, insertion:{x:1,y:2,z:0},height:1,value:"入口\nEntry"}];
  const scene = {curves:[],meshes:[],annotations};
  expect(parseDxfText(exportSceneToDxf(scene)).entities).toMatchObject([
    {kind:"MTEXT",text:"入口\nEntry",position:[1,2,0]},
  ]);
  expect(parseDxfText(exportSceneToDxf(scene,{selectedOnly:true})).entities).toEqual([]);
});
