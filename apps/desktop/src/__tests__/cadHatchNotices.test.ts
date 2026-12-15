import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { CadImportModal } from "../components/CadImportModal";

const fill = [0,"HATCH",8,"PATTERN",2,"ANSI31",70,0,71,0,91,0];
const line = [0,"LINE",8,"AXIS",10,0,20,0,11,6,21,0];
function drawing(records: (string | number)[], block = false) {
  return parseDxfText([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
    ...(block ? [0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"A",...fill,0,"ENDBLK",0,"ENDSEC"] : []),
    0,"SECTION",2,"ENTITIES",...records,0,"ENDSEC",0,"EOF",""].join("\n"));
}
function picker(parsedDoc: ReturnType<typeof drawing>, zh = false, fileName = "plan.DXF") {
  return renderToStaticMarkup(createElement(CadImportModal, {
    open:true, fileName, parsedDoc, zh, onClose:()=>{}, onConfirm:()=>{},
  }));
}

it("keeps the valid neighbor and explains skipped fills before expanding notices", () => {
  const doc = drawing([...fill, ...line, ...fill]);
  const result = cadDocumentToScene(doc);
  expect(result.curves).toHaveLength(1);
  expect(result.meshes).toHaveLength(0);
  const en = picker(doc);
  expect(en.split("</summary>")[0]).toContain("Skipped 2 HATCH records. Other supported entities can still be imported.");
  expect(en).toContain("Skipped 2 unsupported or invalid HATCH records.");
  expect(en.slice(en.lastIndexOf("<button"))).not.toContain('disabled=""');
  expect(picker(doc,true)).toContain("已跳过 2 条填充（HATCH）。其他受支持的图元仍可导入。");
  expect(picker(doc,false,"plan.dwg")).not.toContain("Other supported entities");
});

it("does not promise geometry when none survived, or count block records as instances", () => {
  const empty = picker(drawing(fill));
  expect(empty).toContain("No model entities remain.");
  expect(empty.slice(empty.lastIndexOf("<button"))).toContain('disabled=""');
  expect(picker(drawing(line,true))).toContain("Skipped 1 HATCH record in block definitions.");
  expect(picker(drawing(line))).not.toContain("HATCH");
});

it("does not count an empty INSERT as importable geometry or promise an unselected layer", () => {
  const only = drawing([0,"INSERT",8,"0",2,"A",10,0,20,0],true);
  expect(only.entityCount).toBeGreaterThan(0);
  expect(only.layers.every(layer => layer.entityCount === 0)).toBe(true);
  const html = picker(only);
  expect(html.slice(html.lastIndexOf("<button"))).toContain('disabled=""');
  expect(html).toContain("No model entities remain.");
  expect(html).not.toContain("Other supported entities");

  const off = drawing([...line, ...fill]);
  off.layers.forEach(layer => { layer.visible = false; });
  const zh = picker(off,true);
  expect(zh).toContain("已跳过 1 条填充");
  expect(zh).not.toContain("其他受支持的图元仍可导入");
  expect(zh).not.toContain("没有剩余的模型图元");
});
