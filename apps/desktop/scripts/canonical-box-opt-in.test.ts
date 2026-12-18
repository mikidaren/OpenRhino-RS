import {expect,it} from "vitest";
import {canonicalBoxOptIn} from "./canonical-box-opt-in";

it("leaves the default build off even when the kernel or the developer flag is enabled",()=>{
  expect(canonicalBoxOptIn("build",{})).toBe(false);
  expect(canonicalBoxOptIn("build",{VITE_CANONICAL_KERNEL:"1"})).toBe(false);
  expect(canonicalBoxOptIn("build",{VITE_CANONICAL_KERNEL:"1",VITE_TOMO_CANONICAL_BOX_EXPERIMENT:"1"})).toBe(false);
});
it("ignores a leftover production Box pilot flag instead of failing the build",()=>{
  expect(canonicalBoxOptIn("build",{VITE_TOMO_CANONICAL_BOX_BUILD:"1"})).toBe(false);
});
it("cannot route packaged Box into the retired pilot even when both old flags remain",()=>{
  expect(canonicalBoxOptIn("build",{VITE_TOMO_CANONICAL_BOX_BUILD:"1",VITE_CANONICAL_KERNEL:"1"})).toBe(false);
});
it("does not transfer production authorization to the developer server",()=>{
  expect(canonicalBoxOptIn("serve",{VITE_TOMO_CANONICAL_BOX_BUILD:"1",VITE_CANONICAL_KERNEL:"1"})).toBe(false);
  expect(canonicalBoxOptIn("serve",{VITE_TOMO_CANONICAL_BOX_EXPERIMENT:"1"})).toBe(true);
});
