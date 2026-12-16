import { beforeEach, expect, it, vi } from "vitest";
import { findCommandSpec, resolveCommandInput, suggestCommands } from "./commands";
import { getGapFillR610State, resetGapFillR610State } from "./gapFillR610";
import { executeGapFillR610CommandLazy } from "./lazyGapFillLoader";

beforeEach(resetGapFillR610State);

function cameraContext() {
  const setCameraPreset = vi.fn(), setViewportLayout = vi.fn(), log = vi.fn();
  return {setCameraPreset,setViewportLayout,log};
}

it("resolves the camera command separately from explicit capture tokens, honoring custom aliases", () => {
  expect(findCommandSpec("VIEW")?.name).toBe("View");
  expect(findCommandSpec("_SetView")?.name).toBe("View");
  expect(suggestCommands("view")[0]?.name).toBe("View");
  for (const token of ["ViewCaptureToFile", "Capture", "Screenshot", "RenderPNG"]) {
    expect(resolveCommandInput(token)?.spec.name).toBe("ViewCaptureToFile");
  }
  expect(findCommandSpec("View", { View:"Screenshot" })?.name).toBe("ViewCaptureToFile");
  expect(findCommandSpec("SetView", { SetView:"ZoomExtents" })?.name).toBe("ZoomExtents");
});

it.each([
  ["View View=Top", "top", true],
  ["_View Front", "front", true],
  ["SetView World Right", "right", true],
  ["_SetView _World _Bottom", "bottom", true],
  ["SetView World Perspective", "perspective", false],
  ["View Camera=Iso Single=Yes", "isometric", true],
] as const)("%s updates the expected world camera via the actual command pack", async (raw,preset,single) => {
  const parsed = resolveCommandInput(raw)!;
  const ctx = cameraContext();
  expect(await executeGapFillR610CommandLazy(parsed.spec.name.toLowerCase(), parsed.rawArgs, {...ctx,options:parsed.options})).toBe(true);
  expect(ctx.setCameraPreset.mock.calls).toEqual([[preset]]);
  expect(ctx.setViewportLayout.mock.calls).toEqual(single ? [["single"]] : []);
  expect(ctx.log).toHaveBeenCalledWith("result", expect.stringContaining(preset));
});

it.each(["SetView CPlane Top", "SetView World", "View View=rightish", "View Direction=unknown",
  "View Top Front", "View Constructor", "View Top Bogus=1"])("%s fails without mutating camera or history", async raw => {
  const parsed = resolveCommandInput(raw)!;
  const ctx = cameraContext();
  const before = structuredClone(getGapFillR610State());
  expect(await executeGapFillR610CommandLazy(parsed.spec.name.toLowerCase(), parsed.rawArgs, {...ctx,options:parsed.options})).toBe(true);
  expect(ctx.setCameraPreset).not.toHaveBeenCalled();
  expect(ctx.setViewportLayout).not.toHaveBeenCalled();
  expect(ctx.log).toHaveBeenCalledWith("error", expect.stringContaining("Camera unchanged"));
  expect(getGapFillR610State()).toMatchObject({lastPreset:before.lastPreset,viewUndoStack:before.viewUndoStack,viewRedoStack:before.viewRedoStack});
});
