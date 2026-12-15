import { expect, it } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { parseDxfText } from "../cad/tomoCad";
import { CadImportModal } from "../components/CadImportModal";

it("announces refused conversion within the DXF picker without pretending it succeeded", () => {
  const message = "Nothing was imported. Split the drawing by floor or area and save separate DXF files.";
  const parsedDoc = parseDxfText([0,"SECTION",2,"ENTITIES",0,"LINE",8,"WALL",10,0,20,0,11,4,21,0,0,"ENDSEC",0,"EOF",""].join("\n"));
  const html = renderToStaticMarkup(createElement(CadImportModal, {
    open:true, fileName:"plan.dxf", parsedDoc, conversionProblem:message, onClose:()=>{}, onConfirm:()=>{},
  }));
  expect(html).toMatch(/role="alert"[^>]*>Nothing was imported/);
  expect(html).toContain("plan.dxf");
  expect(html).toContain("WALL");
});
