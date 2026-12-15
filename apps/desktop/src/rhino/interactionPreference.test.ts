import { afterEach, expect, it, vi } from "vitest";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

it("uses Rhino for an unknown profile without overwriting the saved preference", async () => {
  const setItem = vi.fn();
  vi.stubGlobal("localStorage", { getItem: () => "future", setItem });
  const store = await import("./interactionPreference");
  expect(store.viewportInteractionProfile()).toBe("rhino");
  expect(setItem).not.toHaveBeenCalled();
});

it("keeps a device choice across reloads", async () => {
  const data = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => data.get(key),
    setItem: (key: string, value: string) => data.set(key, value),
  });
  const store = await import("./interactionPreference");
  expect(store.setViewportInteractionProfile("sketchup")).toBe(true);
  vi.resetModules();
  expect((await import("./interactionPreference")).viewportInteractionProfile()).toBe("sketchup");
});

it("keeps the session usable when browser storage is blocked", async () => {
  const denied = () => { throw new Error("blocked"); };
  vi.stubGlobal("localStorage", { getItem: denied, setItem: denied });
  const store = await import("./interactionPreference");
  expect(store.viewportInteractionProfile()).toBe("rhino");
  expect(store.setViewportInteractionProfile("sketchup")).toBe(false);
  expect(store.viewportInteractionProfile()).toBe("sketchup");
});
