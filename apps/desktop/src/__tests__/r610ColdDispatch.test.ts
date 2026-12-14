import { beforeEach, expect, it, vi } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { executeGapFillR610CommandLazy, isGapFillPackLoaded, resetLazyGapFillLoader } from "../rhino/lazyGapFillLoader";
import { GAP_FILL_R610_COMMAND_NAMES, isR610Command } from "../rhino/r610Names";

beforeEach(() => resetLazyGapFillLoader());

it("skips unrelated probes and filters only after canonical name resolution", async () => {
  for (const name of ["Box", "Polyline", "Open", "SelAll", "unknown"]) {
    expect(await executeGapFillR610CommandLazy(name, "", {})).toBe(false);
  }
  expect(isGapFillPackLoaded("r610")).toBe(false);
  for (const name of GAP_FILL_R610_COMMAND_NAMES) expect(isR610Command(name)).toBe(true);
  for (const raw of ["_oFfSeTcRv", "tRim", "List", "MyOffset", "customlist"]) {
    const parsed = resolveCommandInput(raw, { MyOffset: "OffsetCrv", CustomList: "List" });
    expect(isR610Command(parsed!.spec.name)).toBe(true);
  }
});

it("checks cold ownership before dispatch and runs a subsequent valid call once", async () => {
  let live = true;
  const setDisplayMode = vi.fn();
  const handle = () => executeGapFillR610CommandLazy("  RenderedViewport ", "", { setDisplayMode }, () => live);
  const pending = handle();
  live = false;
  expect(await pending).toBe(true);
  expect(setDisplayMode).not.toHaveBeenCalled();
  live = true;
  expect(await handle()).toBe(true);
  expect(setDisplayMode).toHaveBeenCalledTimes(1);
});
