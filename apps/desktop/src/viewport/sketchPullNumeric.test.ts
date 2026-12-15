import {expect,it} from "vitest";
import {parseModelLength} from "../core/measurement";
import {createSketchPullPaintLease,sketchPullNumericKey} from "./sketchPullNumeric";
it("starts with numeric input only, accumulates signed complete unit text, and does not coerce prefixes",()=>{
  expect(sketchPullNumericKey("","m")).toBeUndefined();
  expect(sketchPullNumericKey("","Backspace")).toBeUndefined();
  expect(sketchPullNumericKey("","9")).toBe("9");
  let text="";
  for(const key of ["-","2","5","0","m","m"]) text=sketchPullNumericKey(text,key)!;
  expect(parseModelLength(text,"ft")).toBe(-.25);
  expect(parseModelLength("2h","m")).toBeNull();
  expect(sketchPullNumericKey(text,"r")).toBeUndefined();
  expect(sketchPullNumericKey(text,"Backspace")).toBe("-250m");
  expect(parseModelLength("100","cm")).toBe(1);
});
it("a later sample, blur/cancel or changed distance revokes previously painted or pending callbacks",()=>{
  const lease=createSketchPullPaintLease(),mouse=lease.begin();
  expect(mouse()).toBe(true);
  lease.invalidate();expect(mouse()).toBe(false);
  const typed=lease.begin(),replacement=lease.begin();
  expect(typed()).toBe(false);expect(replacement()).toBe(true);
  lease.invalidate();expect(replacement()).toBe(false);
});
