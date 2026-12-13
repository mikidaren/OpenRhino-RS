import { beforeEach, expect, it, vi } from "vitest";
import {
  executeGapFillR92CommandLazy, isGapFillPackLoaded, resetLazyGapFillLoader,
} from "../rhino/lazyGapFillLoader";

beforeEach(() => { resetLazyGapFillLoader(); });

it("does not load R92 when probing common commands", async () => {
  for (const cmd of ["Box", "Polyline", "Open", "SelAll", "unknown"]) {
    expect(await executeGapFillR92CommandLazy(cmd, "", {})).toBe(false);
  }
  expect(isGapFillPackLoaded("r92")).toBe(false);
});

it("handles mixed case and repeat using a single cold validity snapshot", async () => {
  const capture = vi.fn(() => () => true);
  const log = vi.fn();
  for (const cmd of ["  AuDiT3dmFile ", "audit3dmfile"]) {
    expect(await executeGapFillR92CommandLazy(cmd, "", { log }, capture)).toBe(true);
  }
  expect(capture).toHaveBeenCalledTimes(1);
  expect(log).toHaveBeenCalledTimes(2);
  expect(log).toHaveBeenCalledWith("result", expect.stringContaining("Audit3dmFile:"));
});

it("consumes a stale cold command without dispatching into a changed scene", async () => {
  const log = vi.fn();
  const addMesh = vi.fn();
  let revision = 1;
  const pending = executeGapFillR92CommandLazy("subdellipsoid", "", { log, addMesh }, () => {
    const before = revision;
    return () => revision === before;
  });
  revision++;
  expect(await pending).toBe(true);
  expect(log).toHaveBeenCalledWith("error", expect.stringContaining("selection changed"));
  expect(addMesh).not.toHaveBeenCalled();
});
