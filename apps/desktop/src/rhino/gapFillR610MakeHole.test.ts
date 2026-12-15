import { beforeEach, expect, it, vi } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { findCommandSpec, suggestCommands } from "./commands";
import { executeGapFillR610Command, getGapFillR610State, resetGapFillR610State } from "./gapFillR610";
import { executeGapFillR610CommandLazy, tryExecuteGapFillR610CommandSync } from "./lazyGapFillLoader";

beforeEach(resetGapFillR610State);

it.each(["1", "3"])("refuses MakeHole R=%s before updating the mesh or script history", async Radius => {
  // On a 4x3x2 box the old centroid filter deleted the entire top (R=1)
  // or saved an empty object (R=3). Neither operation creates a hole rim.
  const selectedMeshes = vi.fn(() => [{ ...makeBox(4, 3, 2, { x: 0, y: 0, z: 0 }), id: "box", name: "box" }]);
  const write = vi.fn(), log = vi.fn(), setStatus = vi.fn();
  const ctx = { selectedMeshes, addMesh: write, updateMesh: write, removeMeshes: write, selectMeshes: write,
    log, setStatus, options: { Radius, Center: "0,0,1" } };
  const args = "Radius=" + Radius + " Center=0,0,1";
  const before = structuredClone(getGapFillR610State());
  expect(await executeGapFillR610CommandLazy("makehole", args, ctx)).toBe(true);
  expect(tryExecuteGapFillR610CommandSync("makehole", args, ctx)).toBe(true);
  expect(executeGapFillR610Command("MakeHole", args, ctx)).toBe(true);
  expect(write).not.toHaveBeenCalled();
  expect(selectedMeshes).not.toHaveBeenCalled();
  expect(getGapFillR610State()).toEqual(before);
  expect(log).toHaveBeenCalledTimes(3);
  for (const [kind, text] of log.mock.calls) {
    expect(kind).toBe("error");
    expect(text).toMatch(/MakeHole unavailable.*unchanged/);
    expect(setStatus).toHaveBeenCalledWith(text);
  }
});

it("keeps the preview discoverable without claiming round or blind cuts", () => {
  const spec = findCommandSpec("_MakeHole");
  expect(findCommandSpec("bore", { bore: "MakeHole" })).toBe(spec);
  expect(suggestCommands("makehole")[0]).toBe(spec);
  expect(spec?.summary).toMatch(/rectangular mesh through-opening; round and blind cuts unavailable/);
  expect(spec?.prompt).toMatch(/unchanged/);
  expect(spec?.options).toEqual([]);
  expect(executeGapFillR610Command("RoundHole", "")).toBe(false);
});

it.each([
  ["Depth=0.2", /blind.*depth/i],
  ["Radius=1 Depth=0.2", /round.*blind/i],
  ["Width=2", /does not accept options/i],
  ["", /by itself/i],
] as const)("reports the actual unsupported MakeHole request %j without opening a preview", (args, reason) => {
  const log=vi.fn(), write=vi.fn(), selection=vi.fn();
  const before=structuredClone(getGapFillR610State());
  expect(executeGapFillR610Command("makehole",args,{
    selectedMeshes:selection, selectedCurves:selection, addMesh:write, updateMesh:write, removeMeshes:write,
    selectMeshes:write, selectCurves:write, log,
  })).toBe(true);
  expect(log).toHaveBeenCalledWith("error",expect.stringMatching(reason));
  expect(log.mock.calls[0][1]).toMatch(/rectangle.*through-opening.*unchanged/i);
  expect(selection).not.toHaveBeenCalled();
  expect(write).not.toHaveBeenCalled();
  expect(getGapFillR610State()).toEqual(before);
});
