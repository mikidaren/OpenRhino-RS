import { afterEach, expect, it, vi } from "vitest";
import { exportPdf, exportSvg } from "../api/bridge";

afterEach(() => vi.unstubAllGlobals());

it("never sends a side view to the desktop Top-only writer", async () => {
  const invoke = vi.fn().mockResolvedValue("a.svg");
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
  await expect(exportPdf([], [], "a.pdf", "right")).rejects.toThrow("View=Top only");
  await expect(exportSvg([], [], "a.svg", "front")).rejects.toThrow("View=Top only");
  expect(invoke).not.toHaveBeenCalled();
  await expect(exportSvg([], [], "a.svg")).resolves.toBe("a.svg");
  expect(invoke).toHaveBeenCalledTimes(1);
});
