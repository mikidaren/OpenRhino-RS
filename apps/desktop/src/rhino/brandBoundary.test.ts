import { expect, it, vi } from "vitest";
import { findCommandSpec } from "./commands";
import { executeGapFillR611Command, resetGapFillR611State } from "./gapFillR611";
import { executeWorkflowCommandR69, resetWorkflowR69State } from "./workflowCommandsR69";

it("routes historical AI macros to the actual TOMO AI command", () => {
  for (const token of ["AI", "TomoAI", "RhinoAI", "OpenRhinoAI", "MikiRhino"]) {
    expect(findCommandSpec(token)?.name).toBe("TomoAI");
  }
});

it("exports a TOMO3D toolbar manifest and reports no simulated third-party installs", () => {
  resetGapFillR611State();
  resetWorkflowR69State();
  const downloadText = vi.fn();
  const executeRaw = vi.fn();
  const log = vi.fn();
  expect(executeGapFillR611Command("exportruifile", "", { downloadText })).toBe(true);
  const [filename, raw] = downloadText.mock.calls[0];
  expect(filename).toBe("tomo3d-ui.rui");
  expect(JSON.parse(raw).toolbars).toEqual(["Default", "TOMO3D"]);
  expect(executeGapFillR611Command("plugin", "Name=Sample", { log, executeRaw })).toBe(true);
  expect(executeRaw).toHaveBeenCalledWith("PlugInManager");
  expect(executeGapFillR611Command("systeminfo", "", { log })).toBe(true);
  expect(executeWorkflowCommandR69("grasshopperpluginlist", "", { log })).toBe(true);
  const messages = log.mock.calls.map(([, message]) => message).join("\n");
  expect(messages).toContain("SystemInfo — TOMO3D");
  expect(messages).toContain("external plugin inventory unavailable");
  expect(messages).not.toMatch(/RhinoCycles|Grasshopper Player|Sample.*loaded/);
});
