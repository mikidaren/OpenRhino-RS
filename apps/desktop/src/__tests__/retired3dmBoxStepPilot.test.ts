import { describe, expect, it } from "vitest";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import exactApp from "../app/exactAppSessionV2.ts?raw";
// @ts-expect-error -- Vite ?raw import
import legacyRequest from "../app/rhino/useWallPreview.tsx?raw";

describe("retired native Box and STEP dev pilots", () => {
  it("keeps the canonical product entries and no longer dispatches the native Box / ExactExportSTEP experiments", () => {
    expect(app).toContain("runExactPrimitiveV2");
    expect(app).toContain("importExactNative3dmV2");
    expect(exactApp).toContain("controller.queryStep");
    expect(app).not.toMatch(/NativeBoxDevPanel|bindNativeBoxCreation|__NATIVE_3DM_BOX_DEV__/);
    expect(legacyRequest).not.toMatch(/exportExactStep|__EXACT_STEP__|onCommittedBox/);
  });
});
