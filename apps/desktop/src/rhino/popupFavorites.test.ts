import { afterEach, expect, it, vi } from "vitest";

afterEach(() => { vi.unstubAllGlobals(); vi.resetModules(); });

it("accepts only canonical bare palette names, never arguments, aliases, macros or recent exclusions", async () => {
  const { canFavoriteCommand } = await import("./popupFavorites");
  expect(canFavoriteCommand("Box")).toBe(true);
  for (const name of ["L","box","_Box","Box ","Box 1","Box;Move","Box\n","Delete","Enter","Open","Save","Undo","Missing"]) {
    expect(canFavoriteCommand(name)).toBe(false);
  }
});

it("starts empty without writing defaults and stores at most six distinct names in order", async () => {
  let raw: string | null = null;
  const setItem = vi.fn((_key: string, value: string) => { raw = value; });
  vi.stubGlobal("localStorage", { getItem: () => raw, setItem });
  const store = await import("./popupFavorites");
  expect(store.popupFavorites()).toEqual([]);
  expect(setItem).not.toHaveBeenCalled();
  const names = ["Circle","Box","Move","Line","Rectangle","Scale"];
  expect(store.setPopupFavorites(["Circle","L","Delete",...names,"Rotate"])).toBe(true);
  expect(raw).toBe(JSON.stringify(names));
  vi.resetModules();
  const loaded = await import("./popupFavorites");
  expect(loaded.popupFavorites()).toEqual(names);
  loaded.setPopupFavorites([]);
  expect(loaded.popupFavorites()).toEqual([]);
});

it.each(["not JSON",'{"name":"Circle"}','["Box",null,4,"Move;Delete","Box"]'," ".repeat(4096)+'["Box"]'])("handles invalid storage safely", async raw => {
  vi.stubGlobal("localStorage", { getItem: () => raw });
  const { popupFavorites } = await import("./popupFavorites");
  expect(popupFavorites()).toEqual(raw.startsWith('["Box"') ? ["Box"] : []);
});

it("keeps session changes when persistence is blocked", async () => {
  const deny = () => { throw new Error("denied"); };
  vi.stubGlobal("localStorage", {getItem:deny, setItem:deny});
  const store = await import("./popupFavorites");
  expect(store.popupFavorites()).toEqual([]);
  expect(store.setPopupFavorites(["Line"])).toBe(false);
  expect(store.popupFavorites()).toEqual(["Line"]);
});
