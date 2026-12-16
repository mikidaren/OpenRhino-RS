import { afterEach, expect, it, vi } from "vitest";
import { readLayoutPreference, rememberLayoutPreference } from "../app/layoutPreference";

afterEach(() => { vi.unstubAllGlobals(); });

it("defaults to the 3D viewport and remembers explicit workspace choices", () => {
  const data = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, mode: string) => data.set(key, mode),
  });
  expect(readLayoutPreference()).toBe("viewport");
  for (const mode of ["viewport", "blueprint", "split"] as const) {
    rememberLayoutPreference(mode);
    expect(readLayoutPreference()).toBe(mode);
  }
  expect(data.size).toBe(1);
  data.forEach((_, key) => data.set(key, "unsupported"));
  expect(readLayoutPreference()).toBe("viewport");
});

it("keeps layout controls usable when storage is blocked", () => {
  const deny = () => { throw new Error("storage blocked"); };
  vi.stubGlobal("localStorage", { getItem: deny, setItem: deny });
  expect(readLayoutPreference()).toBe("viewport");
  expect(() => rememberLayoutPreference("viewport")).not.toThrow();
});
