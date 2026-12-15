import { expect,it } from "vitest";
import { insetRatio } from "./insetRatio";
it("accepts only an entered ratio in the supported range",()=>{
  expect(insetRatio("0.2")).toBe(.2);
  expect(insetRatio("Ratio = 2e-1")).toBe(.2);
  expect(insetRatio("Ratio=.01")).toBe(.01);
  expect(insetRatio("Ratio=.9")).toBe(.9);
  for(const input of ["","Ratio=bad","0","1","-0.2","Ratio=.2 nonsense","Ratio=2m","Ratio=.2 Ratio=.3"])
    expect(insetRatio(input)).toBeNull();
});
