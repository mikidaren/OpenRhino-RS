import { describe, expect, it } from "vitest";
import { drawingHeightAuthority } from "./drawingHeightAuthority";

describe("CAD height write authority",()=>{
  it("does not conflate a custom-object Z field, storey span, or typed number with a measured component",()=>{
    for(const clue of [
      {kind:"object-nominal" as const,metres:3},
      {kind:"sheet-storey" as const,baseMetres:0,topMetres:4.2},
      {kind:"manual" as const,text:"3000 mm"},
    ]) {
      expect(drawingHeightAuthority("component-model",clue)).toEqual({kind:"needs-component-bounds"});
      if(clue.kind!=="manual")
        expect(drawingHeightAuthority("reference",clue)).toEqual({kind:"needs-manual-height"});
    }
  });

  it("gives an explicitly chosen manual reference a separate classification",()=>{
    expect(drawingHeightAuthority("reference",{kind:"manual",text:" 3000 mm "})).toEqual({
      kind:"reference-only",text:"3000 mm",metres:3,
    });
    for(const text of ["", "NaN", "Infinity m", "-1 m", "3", "0 m", "30 mm on sheet"]){
      expect(drawingHeightAuthority("reference",{kind:"manual",text})).toEqual({kind:"needs-manual-height"});
    }
  });
});
