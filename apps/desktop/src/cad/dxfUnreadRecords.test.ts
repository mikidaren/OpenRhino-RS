import { describe, expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "./tomoCad";

const entity=(kind:string,...fields:(number|string)[])=>[0,kind,...fields];
const dxf=(...records:(number|string)[][])=>[
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",...records.flat(),0,"ENDSEC",0,"EOF","",
].join("\n");
const line=entity("LINE",8,"0",10,0,20,0,30,0,11,5,21,0,31,0);

describe("DXF ordinary import coverage",()=>{
  it("reports unsupported model records without inventing geometry or exposing attributes",()=>{
    const parsed=parseDxfText(dxf(line,entity("ATTDEF",8,"0",1,"Never echo this"),
      entity("ATTDEF",8,"0",2,"LOCAL_TAG"),entity("XLINE",8,"0"),
      entity("CUSTOM_DRAWING_ID",8,"0"),entity("ATTDEF",8,"0",67,1)));
    expect(parsed.entityBreakdown).toEqual({LINE:1});
    expect(parsed.unreadModelRecords).toEqual({
      total:4, types:[{kind:"ATTDEF",count:2},{kind:"OTHER",count:1},{kind:"XLINE",count:1}],
    });
    expect(parsed.skippedPaperSpace).toBe(true);
    expect(JSON.stringify(parsed)).not.toMatch(/Never echo this|LOCAL_TAG|CUSTOM_DRAWING_ID/);
    expect(cadDocumentToScene(parsed).curves).toHaveLength(1);
  });

  it("keeps the report absent for supported records",()=>{
    expect(parseDxfText(dxf(line)).unreadModelRecords).toBeUndefined();
  });
});
