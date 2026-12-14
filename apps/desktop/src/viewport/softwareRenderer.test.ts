import { expect, it } from "vitest";
import { isSoftwareRenderer } from "./softwareRenderer";

it("only reports explicit software drivers, not a generic ANGLE or integrated GPU", () => {
  const driver = (name: unknown) => ({
    getExtension: () => ({ UNMASKED_RENDERER_WEBGL: 0x9246 }),
    getParameter: () => name,
  });
  expect(isSoftwareRenderer(driver("ANGLE (Google, Vulkan, SwiftShader Device)"))).toBe(true);
  expect(isSoftwareRenderer(driver("llvmpipe (LLVM 19.1, 256 bits)"))).toBe(true);
  expect(isSoftwareRenderer(driver("ANGLE (Intel, Intel(R) UHD Graphics Direct3D11)"))).toBe(false);
  expect(isSoftwareRenderer(driver("ANGLE"))).toBe(false);
});

it("stays silent when renderer details are unavailable", () => {
  expect(isSoftwareRenderer({ getExtension: () => null, getParameter: () => undefined })).toBe(false);
  expect(isSoftwareRenderer({ getExtension: () => { throw Error("privacy"); }, getParameter: () => null })).toBe(false);
});
