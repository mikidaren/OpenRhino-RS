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

it("reports only the current drawing's auto-unit conversion, centering and layer notices", () => {
  const a = picker("PLAN_A",0,40000,false);
  expect(a).toContain("Auto (Millimeters → m, ×0.001)");
  expect(a.slice(a.lastIndexOf("<button"))).not.toContain('disabled=""');
  expect(a).toContain("Source XY span (all layers) ≈ 6 × 0 m");
  expect(a).toContain("mm → m");
  expect(a).toContain("m → m");
  expect(a).not.toContain("Original coordinates retained");
  expect(a).toContain("DXF notices (1)");
  expect(a).toContain("not declared in TABLES");
  const b = picker("PLAN_B",4,0,false);
  expect(b).not.toContain("assumes meters");
  expect(b).toContain("Source XY span (all layers) ≈ 6 × 0 m");
  expect(b).toContain("Auto (Millimeters");
  expect(b.slice(b.lastIndexOf("<button"))).not.toContain('disabled=""');
  expect(b).not.toContain("PLAN_A");
  expect(b).not.toContain("Original coordinates retained");
  expect(b).toContain("PLAN_B");
});

it("auto-converts unknown units without blocking import in Chinese", () => {
  const html = picker("标注",999,40000,true);
  expect(html).toContain("自动换算（毫米 (mm) → m, ×0.001）");
  expect(html).toContain("999");
  expect(html).not.toContain("自动模式按米导入");
  expect(html.slice(html.lastIndexOf("<button"))).not.toContain('disabled=""');
  expect(html).toContain("坐标跨度");
  expect(html).toContain("解析提示（2）");
  expect(html).toContain("$INSUNITS 声明冲突、无效或未知");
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

it("preserves a local 40 m plan in mm and auto-centers a distant site in km", () => {
  expect(picker("SITE",4,40000,false)).not.toContain("Moves the imported XY coordinates");
  expect(picker("SITE",7,40,false)).toContain("Moves the imported XY coordinates");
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

it("defaults to reachable visible content, including nested block leaves and annotation-only layers", () => {
  const parsedDoc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    ...["EMPTY","UNUSED","OFF","FROZEN","LOCK","FRAME","LEAF","NOTES","SHEET","NO_PATH"].flatMap(
      name=>[0,"LAYER",2,name,70,name==="FROZEN"?1:name==="LOCK"?4:0,62,name==="OFF"?-3:3]),
    0,"ENDTAB",0,"ENDSEC",0,"SECTION",2,"BLOCKS",
    0,"BLOCK",2,"A",0,"LINE",8,"LEAF",10,0,20,0,11,1000,21,0,0,"ENDBLK",
    0,"BLOCK",2,"B",0,"INSERT",8,"0",2,"A",10,0,20,0,0,"ENDBLK",
    0,"BLOCK",2,"U",0,"LINE",8,"UNUSED",10,0,20,0,11,4000,21,0,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"INSERT",8,"FRAME",2,"B",10,0,20,0,
    ...["OFF","FROZEN","LOCK"].flatMap((n,i)=>[0,"LINE",8,n,10,0,20,1000*i,11,1000,21,1000*i]),
    0,"TEXT",8,"NOTES",10,400,20,200,40,10,1,"NOTE",
    0,"LINE",67,1,8,"SHEET",10,0,20,0,11,841,21,0,
    0,"LWPOLYLINE",8,"NO_PATH",90,0,70,0,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const html = renderToStaticMarkup(createElement(CadImportModal, {
    open:true,fileName:"layers.dxf",parsedDoc,zh:true,onClose:()=>{},onConfirm:()=>{},
  }));
  expect(html).toContain("默认略过 7");
  expect(html).toContain("已选 3 / 10 图层");
  for (const name of ["LEAF","LOCK","NOTES"]) expect(html).toContain(name);
  expect(parsedDoc.layers.filter(l=>l.entityCount>0).map(l=>l.name))
    .toEqual(["OFF","FROZEN","LOCK","LEAF","NOTES"]);
});

it("never blocks modal import while preserving strict unit validation in direct cadDocumentToScene", () => {
  const draw = (...units:(number|string)[]) => parseDxfText([
    0,"SECTION",2,"HEADER",...units,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LINE",8,"PLAN",10,0,20,0,11,6000,21,0,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const mm = [9,"$INSUNITS",70,4], m = [9,"$INSUNITS",70,6];
  for (const parsedDoc of [
    draw(...mm,...m), draw(...m,...mm), draw(...mm,70,6), draw(...mm,0,"ENDSEC",0,"SECTION",2,"HEADER",...m),
    draw(9,"$INSUNITS",1,4), ...["4junk","4.49","4e0","",999].map(v=>draw(9,"$INSUNITS",70,v)),
  ]) {
    const html = renderToStaticMarkup(createElement(CadImportModal, {
      open:true,fileName:"units.dxf",parsedDoc,onClose:()=>{},onConfirm:()=>{},
    }));
    expect(html).toContain("Auto (Millimeters");
    expect(html.slice(html.lastIndexOf("<button"))).not.toContain('disabled=""');
    expect(parsedDoc.warnings.join(" ")).toContain("$INSUNITS");
    expect(()=>cadDocumentToScene(parsedDoc)).toThrow(/unit/i);
    expect(()=>cadDocumentToScene(parsedDoc,{unitScaleOverride:NaN})).toThrow(/unit/i);
    expect(cadDocumentToScene(parsedDoc,{unitScaleOverride:.001}).curves[0].points[1].x).toBe(6);
  }
  for (const doc of [draw(...mm), draw(...mm,...mm)]) {
    expect(doc.unitLabel).toBe("Millimeters");
    expect(cadDocumentToScene(doc).curves[0].points[1].x).toBe(6);
  }
});
