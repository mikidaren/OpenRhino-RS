import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";
import { CadImportModal } from "../components/CadImportModal";

function drawing(...model: (string | number)[]) {
  return parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",0,"LAYER",2,"PLAN",70,0,62,3,0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"UNIT",0,"LINE",8,"0",10,0,20,0,11,1,21,0,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...model,
    0,"LWPOLYLINE",67,1,410,"Sheet1",8,"PLAN",90,4,70,1,10,0,20,0,10,841,20,0,10,841,20,594,10,0,20,594,
    0,"TEXT",67,1,8,"PLAN",10,700,20,40,40,2,1,"TITLE",
    0,"INSERT",67,1,8,"PLAN",2,"UNIT",10,500,20,0,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
}

it("keeps absent/zero model flags and block inheritance on the same layer as a sheet", () => {
  const doc = drawing(0,"LINE",67,0,8,"PLAN",10,0,20,0,11,6,21,0,
    0,"INSERT",8,"PLAN",2,"UNIT",10,2,20,0);
  expect(doc.bounds.max).toEqual([6,0,0]);
  expect(doc.layers).toMatchObject([{name:"PLAN",entityCount:2}]);
  const scene = cadDocumentToScene(doc);
  expect(scene.curves.map(c=>c.layer)).toEqual(["PLAN","PLAN"]);
  expect(scene.curves[1].points[1]).toEqual({x:3,y:0,z:0});
  expect(scene.annotations).toHaveLength(0);
});

it.each([{model:[]}, {model:[0,"INSERT",8,"PLAN",2,"MISSING",10,2,20,0]}])("explains skipped paper space and prevents an empty import even with declared layers", ({model}) => {
  const parsedDoc = drawing(...model);
  expect(parsedDoc.layers.every(l => l.entityCount === 0)).toBe(true);
  const html = renderToStaticMarkup(createElement(CadImportModal, {
    open:true,fileName:"sheet.dxf",parsedDoc,zh:true,onClose:()=>{},onConfirm:()=>{},
  }));
  expect(html).toContain("图纸空间");
  expect(html).toContain("没有可导入的模型图元");
  expect(html.slice(html.lastIndexOf("<button"))).toContain('disabled=""');
});

it("uses the legacy POLYLINE header and leaves a following model path intact", () => {
  const doc = drawing(0,"POLYLINE",67,1,8,"PLAN",66,1,
    0,"VERTEX",10,90,20,0,0,"VERTEX",10,100,20,0,0,"SEQEND",
    0,"POLYLINE",8,"PLAN",66,1,0,"VERTEX",10,1,20,0,0,"VERTEX",10,2,20,0,0,"SEQEND");
  expect(cadDocumentToScene(doc).curves.map(c=>c.points)).toEqual([[{x:1,y:0,z:0},{x:2,y:0,z:0}]]);
});
