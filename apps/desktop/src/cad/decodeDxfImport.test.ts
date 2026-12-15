import { expect, it } from "vitest";
import { decodeDxfImport } from "./decodeDxfImport";
import { parseDxfText } from "./tomoCad";

const encoder = new TextEncoder();
function fixture(version: string, pages: string[], layer: number[]) {
  const header = [0,"SECTION",2,"HEADER",9,"$ACADVER",1,version,
    ...pages.flatMap(p=>[9,"$DWGCODEPAGE",3,p]),9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"LINE",8,""].join("\n");
  return new Uint8Array([...encoder.encode(header),...layer,
    ...encoder.encode("\n10\n1\n20\n2\n11\n3\n21\n4\n0\nENDSEC\n0\nEOF\n")]);
}

it("imports real CP936 bytes for a declared legacy Chinese DXF without mangling the layer or units", () => {
  const bytes = fixture("AC1015",["ANSI_936"],[0xb2,0xe3]);
  const corrupted = parseDxfText(new TextDecoder().decode(bytes));
  expect(corrupted.entities[0].layer).not.toBe("层");
  const doc = parseDxfText(decodeDxfImport(bytes));
  expect(doc.entities[0].layer).toBe("层");
  expect(doc.insunits).toBe(4);
});

it("uses strict UTF-8 for a modern file even under a legacy ANSI declaration", () => {
  const bytes = fixture("AC1021",["ANSI_936"],[...encoder.encode("层")]);
  expect(parseDxfText(decodeDxfImport(bytes)).entities[0].layer).toBe("层");
});

it("does not guess an encoding for malformed, absent, conflicting or unsupported declarations", () => {
  for (const bytes of [
    fixture("AC1015",[],[0xb2,0xe3]), fixture("AC1015",["ANSI_936","ANSI_1252"],[0xb2,0xe3]),
    fixture("AC1015",["ANSI_936"],[0xc7]), fixture("AC1021",["ANSI_936"],[0xb2,0xe3]),
    fixture("AC1015",["ANSI_1252"],[0xb2,0xe3]),
  ]) expect(()=>decodeDxfImport(bytes)).toThrow(/DXF_ENCODING/);
});

it("honors a coherent legacy declaration even when the byte pair is also valid UTF-8", () => {
  const bytes = fixture("AC1015",["ANSI_936"],[0xc7,0xbd]);
  expect(new TextDecoder("utf-8",{fatal:true}).decode(bytes)).toContain("ǽ");
  expect(parseDxfText(decodeDxfImport(bytes)).entities[0].layer).toBe("墙");
});

it("honors an explicit UTF-8 BOM rather than a stale ANSI tag", () => {
  const bytes = new Uint8Array([0xef,0xbb,0xbf,...fixture("AC1015",["ANSI_936"],[...encoder.encode("墙")])]);
  expect(parseDxfText(decodeDxfImport(bytes)).entities[0].layer).toBe("墙");
});
