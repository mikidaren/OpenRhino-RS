import {expect,it} from "vitest";
import {canonicalBoxOptIn} from "./canonical-box-opt-in";

it("leaves the default build off even when the kernel or the developer flag is enabled",()=>{
  expect(canonicalBoxOptIn("build",{})).toBe(false);
  expect(canonicalBoxOptIn("build",{VITE_CANONICAL_KERNEL:"1"})).toBe(false);
  expect(canonicalBoxOptIn("build",{VITE_CANONICAL_KERNEL:"1",VITE_TOMO_CANONICAL_BOX_EXPERIMENT:"1"})).toBe(false);
});
it("allows a deliberate production pilot only with the genuine kernel option",()=>{
  expect(()=>canonicalBoxOptIn("build",{VITE_TOMO_CANONICAL_BOX_BUILD:"1"})).toThrow(/requires VITE_CANONICAL_KERNEL=1/);
  expect(canonicalBoxOptIn("build",{VITE_TOMO_CANONICAL_BOX_BUILD:"1",VITE_CANONICAL_KERNEL:"1"})).toBe(true);
});
it("does not transfer production authorization to the developer server",()=>{
  expect(canonicalBoxOptIn("serve",{VITE_TOMO_CANONICAL_BOX_BUILD:"1",VITE_CANONICAL_KERNEL:"1"})).toBe(false);
  expect(canonicalBoxOptIn("serve",{VITE_TOMO_CANONICAL_BOX_EXPERIMENT:"1"})).toBe(true);
});
