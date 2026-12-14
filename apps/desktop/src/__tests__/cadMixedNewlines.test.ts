import { expect, it } from "vitest";
import { parseDxfText } from "../cad/tomoCad";

it("keeps DXF pairs aligned across mixed line endings, malformed codes and empty values", () => {
  const lines = [
    0,"SECTION",2,"ENTITIES",0,"MTEXT",8,"中文",3,"楼 ",3,"",1," 层",
    "bad","0",0,"LINE",10,10,20,12,11,16,21,19,0,"ENDSEC",0,"EOF",
  ];
  const canonical = parseDxfText(lines.join("\n"));
  expect(canonical.entities).toMatchObject([
    { kind: "MTEXT", text: "楼  层" },
    { kind: "LINE", start: [10,12,0], end: [16,19,0] },
  ]);
  for (const endings of [["\r"], ["\r\n"], ["\r","\r\n","\n","\r\n"]]) {
    const mixed = lines.map((line,i) => (i ? endings[i % endings.length] : "") + line).join("");
    expect(parseDxfText(mixed)).toEqual(canonical);
    expect(parseDxfText(mixed + "\n999")).toEqual(canonical);
  }
});
