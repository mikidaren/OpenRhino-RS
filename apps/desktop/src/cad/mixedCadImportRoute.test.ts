import { describe,expect,it } from "vitest";
import { MAX_MIXED_CAD_IMPORT_BYTES,mayRouteMixedCadImport } from "./mixedCadImportRoute";

const encode=(tags:string[])=>new TextEncoder().encode(tags.join("\r\n"));
const header=(unit:string)=>["0","SECTION","2","HEADER","9","$INSUNITS","70",unit,"0","ENDSEC"];
const section=(name:string,...tags:string[])=>["0","SECTION","2",name,...tags,"0","ENDSEC"];
const source=(...sections:string[][])=>encode([...sections.flat(),"0","EOF"]);
const unsupported=["0","LINE","0","TEXT","0","XLINE"];

describe("mixed DXF worker routing hint (never authority)",()=>{
  it("routes possible unitless mixes, with or without a header or incidental unsupported entities",()=>{
    expect(mayRouteMixedCadImport(source(section("ENTITIES",...unsupported)))).toBe(true);
    const bytes=encode(["\uFEFF  0", " section ", " 2 ","entities","0000","Line","0000"," arc  ","0","ENDSEC","0","EOF"]);
    expect(mayRouteMixedCadImport(bytes)).toBe(true);
    expect(mayRouteMixedCadImport(source(header("0"),section("ENTITIES",...unsupported)))).toBe(true);
  });

  it("keeps pure LINE, declared units, unrelated sections, and text values on the standard route",()=>{
    expect(mayRouteMixedCadImport(source(section("ENTITIES","0","LINE","1","TEXT")))).toBe(false);
    expect(mayRouteMixedCadImport(source(section("BLOCKS","0","TEXT"),section("ENTITIES","0","LINE")))).toBe(false);
    expect(mayRouteMixedCadImport(source(header("4"),section("ENTITIES",...unsupported)))).toBe(false);
    expect(mayRouteMixedCadImport(source(section("ENTITIES",...unsupported),header("6")))).toBe(false);
    expect(mayRouteMixedCadImport(source(section("ENTITIES","0","ARC","0","TEXT")))).toBe(false);
    expect(mayRouteMixedCadImport(new Uint8Array(MAX_MIXED_CAD_IMPORT_BYTES+1))).toBe(false);
  });
});
