import { expect, it } from "vitest";
import { exportSceneToDxf } from "../cad/tomoCad";

it("writes the DXF MTEXT subclass after layer and before its fields", () => {
  const data = {kind:"text" as const, layer:"标注", insertion:{x:5,y:6,z:.75},height:.25};
  const out = exportSceneToDxf({curves:[], meshes:[], annotations:[
    {...data,id:"a",value:"入口"},
    {...data,id:"b",value:"坡道\n下行\n出口"},
  ]});
  expect(out).toContain("0\nMTEXT\n100\nAcDbEntity\n8\n标注\n100\nAcDbMText\n10\n5\n");
  expect(out).toContain("1\n坡道\\P下行\\P出口\n");
  expect(out).toContain("1\n入口\n");
});
