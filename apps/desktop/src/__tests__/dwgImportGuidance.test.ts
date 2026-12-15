import { expect, it } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { CadImportModal } from "../components/CadImportModal";
import { inspectDwgBytes } from "../cad/tomoCad";

function dialog(signature: string, zh: boolean) {
  return renderToStaticMarkup(createElement(CadImportModal, {
    open: true, parsedDoc: null, fileName: "Plan-A.dwg", dwgInfo: inspectDwgBytes(new TextEncoder().encode(signature)),
    zh, onClose: () => {}, onConfirm: () => { throw Error("Should not import"); },
  }));
}

it("names a recognized current file, explains how to obtain a DXF, and offers no import action", () => {
  const en = dialog("AC1032", false);
  expect(en).toContain("Plan-A.dwg");
  expect(en).toContain("AC1032");
  expect(en).toContain("Save As");
  expect(en).toContain("ASCII DXF");
  expect(en).toContain("No geometry was decoded or imported");
  expect(dialog("AC1032", true)).toContain("另存为 ASCII DXF");
});

it("tells users to verify an unrecognized file before trying conversion", () => {
  const en = dialog("%PDF-1", false);
  expect(en).toContain("Unrecognized DWG header");
  expect(en).toContain("Do not just rename the extension");
  expect(en).not.toContain("Save As");
  expect(dialog("%PDF-1", true)).toContain("不要只改文件后缀");
});
