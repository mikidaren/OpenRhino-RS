import { it, expect } from "vitest";
import { singleExtrudeProfile } from "./curveExtrudeSelection";

it("requires one selected, resolved curve and no mesh for the single-profile dot",()=>{
  const a={id:"a"}, b={id:"b"};
  expect(singleExtrudeProfile(["a"],[],[a])).toBe(a);
  expect(singleExtrudeProfile(["a","b"],[],[a,b])).toBeUndefined();
  expect(singleExtrudeProfile(["a","b"],[],[a])).toBeUndefined();
  expect(singleExtrudeProfile(["a"],["box"],[a])).toBeUndefined();
  expect(singleExtrudeProfile(["a"],[],[b])).toBeUndefined();
  expect(singleExtrudeProfile(["a"],[],[])).toBeUndefined();
});
