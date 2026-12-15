import { renderToStaticMarkup } from "react-dom/server";
import { expect,it } from "vitest";
import { parseDxfText } from "../cad/tomoCad";
import CadImportModal from "./CadImportModal";

const base=parseDxfText("0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nA\n10\n0\n20\n0\n11\n6\n21\n0\n0\nENDSEC\n0\nEOF\n");
const inserts={...base,entityBreakdown:{...base.entityBreakdown,INSERT:1}};
const noop=()=>{};
const render=(fileName:string, parsedDoc=base, pilot=false)=>renderToStaticMarkup(<CadImportModal
  open fileName={fileName} parsedDoc={parsedDoc} onClose={noop} onConfirm={noop}
  onConfirmReadOnlyReferences={pilot?noop:undefined} readOnlyReferenceProblem="example refusal" />);

it("offers only supported DXF reference capability and starts in ordinary mode",()=>{
  for(const html of [render("plan.dxf",inserts),render("plan.dwg",inserts,true),render("plan.dxf",base,true)]) {
    expect(html).not.toContain("Import blocks as read-only references");
  }
  const offered=render("PLAN.DXF",inserts,true);
  expect(offered).toContain("Import blocks as read-only references");
  expect(offered).not.toContain("example refusal");
});
