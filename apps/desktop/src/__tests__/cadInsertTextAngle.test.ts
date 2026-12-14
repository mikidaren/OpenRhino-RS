import { expect, it } from "vitest";
import { cadDocumentToScene, exportSceneToDxf, parseDxfText } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

it("composes horizontal block label angles for storage and exchange only", () => {
  const doc = parseDxfText([
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"A",
    0,"TEXT",10,0,20,0,40,1,50,15,1,"入口",
    0,"MTEXT",10,1,20,0,40,1,50,35,1,"坡道\\P下行",
    0,"MTEXT",10,2,20,0,40,1,11,0,21,1,31,0,1,"竖向\\P示意",
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",2,"A",10,6,20,3,50,90,
    0,"TEXT",10,1,20,0,40,1,50,15,1,"独立",
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const {annotations} = cadDocumentToScene(doc);
  const saved = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({annotations}));
  if (!saved.ok) throw Error(saved.error);
  const angles = [105,125,180,15];
  expect(saved.project.annotations).toMatchObject(angles.map(rotation=>({rotation})));
  const out = exportSceneToDxf({meshes:[],curves:[],annotations:saved.project.annotations});
  expect(parseDxfText(out).entities.map(e=>e.rotation)).toEqual(angles);
});

it("keeps standalone planar MTEXT directions through DXF exchange, respecting the last representation", () => {
  const doc = parseDxfText([
    0,"SECTION",2,"ENTITIES",
    0,"MTEXT",10,1,20,0,40,1,11,0,21,1,31,0,1,"坡道\\P下行",
    0,"MTEXT",10,2,20,0,40,1,50,35,11,1,21,1,31,0,1,"入口",
    0,"MTEXT",10,3,20,0,40,1,11,1,21,1,31,0,50,35,1,"出口",
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const { annotations } = cadDocumentToScene(doc);
  const out = exportSceneToDxf({ meshes: [], curves: [], annotations });
  expect(parseDxfText(out).entities.map(e => e.rotation)).toEqual([90, 45, 35]);
});
