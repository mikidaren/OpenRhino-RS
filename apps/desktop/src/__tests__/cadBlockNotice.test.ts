import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { cadDocumentToScene, inspectDwgBytes, parseDxfText } from "../cad/tomoCad";
import { CadImportModal } from "../components/CadImportModal";

function drawing(xs: number[]) {
  return parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"BAY",0,"LINE",8,"0",10,0,20,0,11,6000,21,0,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...xs.flatMap(x => [0,"INSERT",8,"GRID",2,"BAY",10,x,20,0]),
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
}

function render(xs: number[] | null, zh: boolean) {
  return renderToStaticMarkup(createElement(CadImportModal, {
    open:true, fileName:xs ? "plan.dxf" : "plan.dwg", zh,
    parsedDoc:xs ? drawing(xs) : null,
    dwgInfo:xs ? null : inspectDwgBytes(new TextEncoder().encode("AC1027")),
    onClose:()=>{}, onConfirm:()=>{},
  }));
}

it("explains shared block expansion before import, not for unused definitions", () => {
  const refs = [0,6000];
  const {curves} = cadDocumentToScene(drawing(refs));
  expect(curves.map(c=>c.points.map(p=>p.x))).toEqual([[0,6],[6,12]]);
  expect(curves[0].id).not.toEqual(curves[1].id);
  expect(render(refs,true)).toContain("不保留共享块定义");
  expect(render(refs,false)).toContain("independent objects");
  expect(render([],false)).not.toContain("independent objects");
});

it("reports header-only DWG diagnostics without claiming conversion, import, or upload", () => {
  const zh = render(null,true);
  const en = render(null,false);
  expect(zh).toContain("当前版本只识别了 DWG 文件头");
  expect(zh).toContain("未解析或导入几何，文件也没有上传");
  expect(en).toContain("recognized only the DWG header");
  expect(en).toContain("No geometry was decoded or imported. The file was not uploaded.");
  expect(zh).toContain("另存为 ASCII DXF");
  expect(en).toContain("ASCII DXF copy");
  expect(zh).not.toContain("导入 CAD");
  expect(en).not.toContain("Import CAD");
  expect(en).not.toContain("independent objects");
  expect(zh).not.toContain("不保留共享块定义");
});
