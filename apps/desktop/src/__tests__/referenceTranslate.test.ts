import { expect, it } from "vitest";
import { translateReference } from "../components/ReferenceImagesPanel";
import type { ReferenceImage } from "../core/referenceImage";

const sheet: ReferenceImage = {
  id:"s", name:"s", plane:"top", width:30, height:15, pixelWidth:40, pixelHeight:20,
  origin:{x:11,y:22,z:33}, opacity:.5, visible:true, mimeType:"image/png", dataUrl:"",
};
const mark={u:.25,v:.75};
it("moves one image point only within the drawing plane, preserving size and mirroring",()=>{
  for (const plane of ["top","front","right"] as const) {
    for (const flipHorizontal of [true,false]) {
      const image={...sheet,plane,flipHorizontal};
      const h=10+(flipHorizontal?-7.5:7.5), v=5+3.75;
      const origin=plane==="top"?{x:h,y:v,z:33}:plane==="right"?{x:11,y:h,z:v}:{x:h,y:22,z:v};
      expect(translateReference(image,mark,[10,5])).toEqual({...image,origin});
    }
  }
});
it("refuses invalid and out-of-range destinations",()=>{
  expect(translateReference(sheet,mark,[Infinity,5])).toBeNull();
  expect(translateReference(sheet,mark,[1e9,5])).toBeNull();
});
