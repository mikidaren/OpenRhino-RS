import { afterEach, expect, it, vi } from "vitest";
import { exportPdf, exportSvg } from "../api/bridge";
import type { CurveData } from "../types/blueprint";

afterEach(() => vi.unstubAllGlobals());

it("passes unprojected 3D points and explicit views to the native elevation writer", async () => {
  const invoke = vi.fn().mockResolvedValue("done");
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
  const curves: CurveData[] = [
    { kind: "Line", closed: false, points: [{x:0,y:0,z:0}, {x:3.2,y:0,z:2.4}] },
    { kind: "Line", closed: false, points: [{x:0,y:0,z:0}, {x:0,y:2.4,z:0}] },
  ];
  const before = JSON.stringify(curves);
  for (const view of ["front","right"] as const) {
    for (const format of ["svg","pdf"] as const) {
      const path = view + "." + format;
      await (format === "svg" ? exportSvg : exportPdf)([], curves, path, view);
      expect(invoke.mock.calls[invoke.mock.calls.length - 1]?.slice(0,2)).toEqual([
        "export_sheet_view", { meshes: [], curves, path, view, format },
      ]);
    }
  }
  expect(JSON.stringify(curves)).toEqual(before);
});

it("never retries a side view with a Top-only host", async () => {
  const invoke = vi.fn().mockRejectedValueOnce(new Error("unknown command")).mockResolvedValue("a.svg");
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
  await expect(exportPdf([], [], "a.pdf", "right")).rejects.toThrow("unknown command");
  expect(invoke).toHaveBeenCalledTimes(1);
  await expect(exportSvg([], [], "a.svg")).resolves.toBe("a.svg");
  expect(invoke.mock.calls[1][0]).toBe("export_svg");
});
