import {expect,it} from "vitest";
import {aiExactBoxInput} from "../aiBoxReceipt";
import {parseExplicitCanonicalBox} from "./canonicalBoxInput";

it("gives the explicit manual command and natural-language plan identical centered owner input",()=>{
  expect(parseExplicitCanonicalBox("Width=4.125 Depth=2.75 Height=1.9")).toEqual(
    aiExactBoxInput("Draw a box 4.125 × 2.75 × 1.9 m"));
  expect(parseExplicitCanonicalBox("Width=4.125 Depth=2.75 Height=1.9 Center=1,2,7")?.placement.origin)
    .toEqual({x:1,y:2,z:6.05});
});
it.each(["","Width=4 Depth=3","Width=4mm Depth=3 Height=2","Width=4 Width=5 Depth=3 Height=2",
    "Width=4 Depth=3 Height=0","Width=4 Depth=3 Height=2 Center=1,2","Width=4 Depth=3 Height=2 Center=oops",
    "Width=4 Depth=3 Height=2 \n Move"])("does not stage unsupported commands (%s)",raw=>{
  expect(parseExplicitCanonicalBox(raw)).toBeNull();
});
