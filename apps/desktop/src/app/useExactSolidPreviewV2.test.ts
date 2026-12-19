import {expect,it} from "vitest";
import {acceptsExactSolidPreviewEnterV2} from "./useExactSolidPreviewV2";

const target=(tagName:string,value?:string,command=false)=>
  ({tagName,value,matches:(selector:string)=>command&&selector==="input.command-bar__input"}) as unknown as EventTarget;

it("lets only viewport, document surface, or an empty command bar confirm a preview with Enter",()=>{
  expect(acceptsExactSolidPreviewEnterV2(target("CANVAS"))).toBe(true);
  expect(acceptsExactSolidPreviewEnterV2(target("BODY"))).toBe(true);
  expect(acceptsExactSolidPreviewEnterV2(target("INPUT","  ",true))).toBe(true);
  expect(acceptsExactSolidPreviewEnterV2(target("INPUT","Distance",true))).toBe(false);
  expect(acceptsExactSolidPreviewEnterV2(target("INPUT","",false))).toBe(false);
  // Pressing Enter on a focused Cancel button must not commit the old preview.
  expect(acceptsExactSolidPreviewEnterV2(target("BUTTON"))).toBe(false);
  expect(acceptsExactSolidPreviewEnterV2(target("TEXTAREA",""))).toBe(false);
  expect(acceptsExactSolidPreviewEnterV2(null)).toBe(false);
  expect(acceptsExactSolidPreviewEnterV2(target("CANVAS"),{repeat:true})).toBe(false);
  expect(acceptsExactSolidPreviewEnterV2(target("INPUT","",true),{isComposing:true})).toBe(false);
  expect(acceptsExactSolidPreviewEnterV2(target("BODY"),{ctrlKey:true})).toBe(false);
});
