import { expect, it } from "vitest";
import { lockedFaceOccludes } from "./lockedFaceOcclusion";

it("blocks an opaque locked face but does not treat a transparency flag alone as visual transparency",()=>{
  expect(lockedFaceOccludes("shaded",{opacity:1},false)).toBe(true);
  expect(lockedFaceOccludes("rendered",{transparent:true,opacity:1},false)).toBe(true);
});
it.each(["xray","ghosted","wireframe"])("keeps intentional %s pick-through",mode=>{
  expect(lockedFaceOccludes(mode,{opacity:1},false)).toBe(false);
});
it("preserves transparent, invisible, non-color-writing, and clipped reference surfaces",()=>{
  expect(lockedFaceOccludes("shaded",{transparent:true,opacity:.6},false)).toBe(false);
  expect(lockedFaceOccludes("concept",{visible:false},false)).toBe(false);
  expect(lockedFaceOccludes("shaded",{colorWrite:false},false)).toBe(false);
  expect(lockedFaceOccludes("shaded",{wireframe:true},false)).toBe(false);
  expect(lockedFaceOccludes("shaded",{opacity:1},true)).toBe(false);
});
