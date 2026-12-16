import { afterEach, describe, expect, it, vi } from "vitest";
import { readLayoutPreference, rememberLayoutPreference } from "./layoutPreference";

afterEach(() => vi.unstubAllGlobals());

describe("startup layout", () => {
  it.each([null, "", "unknown"])("uses the 3D viewport without a valid choice (%s)", (mode) => {
    vi.stubGlobal("localStorage", { getItem: () => mode });
    expect(readLayoutPreference()).toBe("viewport");
  });

  it("defaults to 3D even if browser storage is blocked", () => {
    vi.stubGlobal("localStorage", { getItem: () => { throw new Error("Storage blocked"); } });
    expect(readLayoutPreference()).toBe("viewport");
  });

  it.each(["viewport", "split", "blueprint"] as const)("restores explicit %s", (mode) => {
    const storage = new Map<string, string>();
    vi.stubGlobal("localStorage", { getItem: storage.get.bind(storage), setItem: storage.set.bind(storage) });
    rememberLayoutPreference(mode);
    expect(readLayoutPreference()).toBe(mode);
  });
});
