import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { CadImportModal } from "../components/CadImportModal";

function picker(layer: string, units: number, x: number, zh: boolean) {
  const parsedDoc = parseDxfText([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,units,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"LINE",8,layer,10,x,20,0,11,x+6000,21,0,0,"ENDSEC",0,"EOF",""].join("\n"));
  return renderToStaticMarkup(createElement(CadImportModal, {
    open:true,fileName:"plan.dxf",parsedDoc,zh,onClose:()=>{},onConfirm:()=>{},
  }));
}

it("reports only the current drawing's unit fallback, centering and layer notices", () => {
  const a = picker("PLAN_A",0,40000,false);
  expect(a).toContain("Choose the drawing unit");
  expect(a.slice(a.lastIndexOf("<button"))).toContain('disabled=""');
  expect(a).not.toContain("XY span");
  expect(a).toContain("mm → m");
  expect(a).toContain("m → m");
  expect(a).toContain("Center to Origin is on");
  expect(a).toContain("DXF notices (1)");
  expect(a).toContain("not declared in TABLES");
  const b = picker("PLAN_B",4,0,false);
  expect(b).not.toContain("assumes meters");
  expect(b).toContain("Source XY span (all layers) ≈ 6 × 0 m");
  expect(b).toContain("Auto (Millimeters");
  expect(b.slice(b.lastIndexOf("<button"))).not.toContain('disabled=""');
  expect(b).not.toContain("PLAN_A");
  expect(b).not.toContain("Center to Origin is on");
  expect(b).toContain("PLAN_B");
});

it("explains unknown units and the current centering choice in Chinese", () => {
  const html = picker("标注",999,40000,true);
  expect(html).toContain("请选择原图单位");
  expect(html).toContain("999");
  expect(html).not.toContain("自动模式按米导入");
  expect(html.slice(html.lastIndexOf("<button"))).toContain('disabled=""');
  expect(html).not.toContain("坐标跨度");
  expect(html).toContain("导入时将归零到原点");
  expect(html).toContain("解析提示（1）");
});

it("keeps the unitless scale contract for direct imports outside the picker", () => {
  const doc = parseDxfText([0,"SECTION",2,"ENTITIES",0,"LINE",10,0,20,0,11,6000,21,0,0,"ENDSEC",0,"EOF",""].join("\n"));
  expect(cadDocumentToScene(doc).curves[0].points[1].x).toBe(6000);
  expect(cadDocumentToScene(doc,{unitScaleOverride:.001}).curves[0].points[1].x).toBe(6);
});

it("does not invent a span for unavailable or point-only bounds", () => {
  const parsedDoc = parseDxfText([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"POINT",10,6000,20,4000,0,"ENDSEC",0,"EOF",""].join("\n"));
  for (const [valid, x] of [[true,6000],[false,12000],[true,Infinity]] as const) {
    const html = renderToStaticMarkup(createElement(CadImportModal, {
      open:true, fileName:"point.dxf",
      parsedDoc:{...parsedDoc,bounds:{...parsedDoc.bounds,valid,max:[x,4000,0]}},
      onClose:()=>{},onConfirm:()=>{},
    }));
    expect(html).not.toContain("XY span");
  }
});

it("preserves a local 40 m plan in mm and offers centering for a distant site in km", () => {
  expect(picker("SITE",4,40000,false)).not.toContain("Center to Origin is on");
  expect(picker("SITE",7,40,false)).toContain("Center to Origin is on");
});

it("warns only when the initial selection contains a source layer restriction", () => {
  const notice = (flags: number, color: number, zh = false) => {
    const parsedDoc = parseDxfText([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
      0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",0,"LAYER",2,"GRID",70,flags,62,color,
      0,"ENDTAB",0,"ENDSEC",0,"SECTION",2,"ENTITIES",0,"LINE",8,"GRID",10,0,20,0,11,1000,21,0,
      0,"ENDSEC",0,"EOF",""].join("\n"));
    return renderToStaticMarkup(createElement(CadImportModal, {
      open:true,fileName:"grid.dxf",parsedDoc,zh,onClose:()=>{},onConfirm:()=>{},
    }));
  };
  expect(notice(4,3)).toContain("New layers are visible and editable");
  expect(notice(4,3,true)).toContain("新图层可见且可编辑");
  // Frozen and off layers start unchecked, even when locked.
  for (const html of [notice(0,3),notice(5,3),notice(4,-3)]) expect(html).not.toContain("Source locks");
});
