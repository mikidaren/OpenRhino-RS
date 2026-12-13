import { describe,expect,it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { hasNativeFillOptions } from "./nativeSubDEdit";

describe("Fill routing when ordinary geometry is selected",()=>{
  it("keeps plain Fill on the ordinary path, including a bare macro segment",()=>{
    const bare=resolveCommandInput("Fill")!;
    expect(hasNativeFillOptions(bare)).toBe(false);
    const macro={...bare,hasExplicitArgs:true};
    expect(hasNativeFillOptions(macro)).toBe(false);
  });
  it("keeps explicit or unsupported options out of the generic mesh fan fallback",()=>{
    for(const raw of ["Fill Mode=Triangulated","Fill FaceType=Triangulated","Fill SingleFace",
      "Fill Automatic","Fill Mode=TriangleFan","Fill Unknown=1"]){
      expect(hasNativeFillOptions(resolveCommandInput(raw)!)).toBe(true);
    }
    expect(hasNativeFillOptions({rawArgs:"",options:{Mode:"Triangulated"}})).toBe(true);
  });
});
