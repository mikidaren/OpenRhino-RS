import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene, exportSceneToDxf } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const dxf = [0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"CIRCLE",8,"RING",10,3000,20,2000,30,450,40,1500,0,"ENDSEC",0,"EOF",""].join("\n");

it("retains the XY circle and its elevation across project save and DXF reimport", () => {
  const {curves} = cadDocumentToScene(parseDxfText(dxf));
  const opened = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({curves}));
  if (!opened.ok) throw Error(opened.error);
  expect(opened.project.curves).toEqual(curves);
  const out = exportSceneToDxf({curves:opened.project.curves,meshes:[]},{insunits:4,unitScale:1000});
  const doc = parseDxfText(out);
  expect(doc.entities).toMatchObject([{kind:"CIRCLE",layer:"RING",center:[3000,2000,450],radius:1500}]);
  expect(cadDocumentToScene(doc).curves).toEqual(curves);
});

it("does not replace a deformed circle with a best fit and retains its scaled elevation", () => {
  const scene = cadDocumentToScene(parseDxfText(dxf));
  scene.curves[0].points[3].x += .2;
  const out = exportSceneToDxf(scene,{unitScale:1000,originOffset:[0,0,-900]});
  const [entity] = parseDxfText(out).entities;
  expect(entity.kind).toBe("LWPOLYLINE");
  expect(entity.vertices?.[3].p).toEqual([scene.curves[0].points[3].x*1000,scene.curves[0].points[3].y*1000,-450]);
});
