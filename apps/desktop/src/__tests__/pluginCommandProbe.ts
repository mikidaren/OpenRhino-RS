import { expect, vi } from "vitest";
import type { PluginCommandContext } from "../app/commands/pluginCommands";
import type { TriMeshData } from "../types/blueprint";
import { submitNamedTool } from "./submitNamedTool";

export function context(meshes: TriMeshData[] = []) {
  return {
    sceneSource: () => ({ layers: [], hidden: [], displayUnits: "m", lighting: {} }),
    allMeshesNow: () => meshes, finishCreatedMesh: vi.fn(), finishCreatedCurve: vi.fn(),
    log: vi.fn(), openPluginManager: vi.fn(), setEnabledPluginCount: vi.fn(),
    commit: vi.fn(() => true), uniqueMeshName: name => name, uniqueCurveName: name => name,
    attachAndSyncNewBlockObjects: () => ({
      extraMeshes: [], extraCurves: [], patch: { blocks: [], blockInstances: [] },
    }),
    activeLayerRef: { current: "Research" }, archPropsMapRef: { current: {} },
    sceneMeshesRef: { current: meshes }, sceneCurvesRef: { current: [] },
    lastCreatedIdsRef: { current: [] }, lastCurveRef: { current: null },
  } satisfies PluginCommandContext;
}

/** Exercise discovery, lazy registration, dispatch and the engine's actual mesh output. */
export async function expectPluginMesh(id: string, command: string, label: string) {
  const ctx = context();
  const events = await submitNamedTool(command, {
    async handlePluginCommand(name, args) {
      const { executePluginCommand } = await import("../app/commands/pluginCommands");
      return executePluginCommand(ctx, name, args);
    },
  });
  expect(events).toContain("last:" + command);
  const { pluginRegistry } = await import("../plugins/sdk");
  expect(pluginRegistry.resolveCommand(command)?.manifest.id).toBe(id);
  const call = ctx.finishCreatedMesh.mock.calls.find(([, title]) => title === label);
  expect(call?.[0].positions.length).toBeGreaterThan(0);
  expect(call?.[0].indices.length).toBeGreaterThan(0);
  expect(ctx.log).toHaveBeenCalledWith("result", expect.any(String));
}
