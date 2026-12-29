import { expect, it, vi } from "vitest";
import { context } from "../__tests__/pluginCommandProbe";
import { executePluginCommand, type PluginCommandContext } from "../app/commands/pluginCommands";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { defaultArchProps } from "../rhino/arch";
import type { TriMeshData } from "../types/blueprint";
import { readScene } from "./scene";
import { pluginRegistry } from "./sdk";

function roof(id: string): TriMeshData {
  return { id, layer: "Site", name: "Roof", color: [50, 60, 70], positions: [[0,0,0],[1,0,0],[0,2,3]],
    normals: [], indices: [0,1,2], edges: [] };
}

const projection: KernelReadProjectionV2 = {
  documentId: "native", revision: 7, unavailable: [], undoDepth: 1, redoDepth: 0,
  caches: [{
    bodyId: "shed", placement: {
      origin: { x: -2, y: 3, z: 5 }, x_axis: { x: 0, y: 1, z: 0 },
      y_axis: { x: -1, y: 0, z: 0 }, normal: { x: 0, y: 0, z: 1 },
    },
    positions: [[0,0,0],[1,0,0],[0,2,3]], indices: [0,1,2], edges: [], normals: [],
    triangleFaceIds: ["roof"], edgeSegmentIds: [],
  }],
  documentGraph: {
    status: "ready", ifc: [{ id: "shed", class: "IfcRoof", predefined: null, storey: "L2" }],
    unitSystem: 2, metresPerUnit: 0.001, sourceOmissions: [], layers: [], materials: [], groups: [],
    definitions: [], objects: [], instances: [], definitionViews: [],
  },
};

it("projects native placement once and isolates BIM, visibility and the render sun in world metres", () => {
  const site = { latitude: 39.9, longitude: 116.4, utc: 8, north: 0, date: "2026-06-21", minutes: 720 };
  const mesh = roof("ordinary");
  const ctx: PluginCommandContext = {
    ...context([mesh, roof("hidden"), roof("shed")]),
    archPropsMapRef: { current: { ordinary: defaultArchProps(mesh) } },
    sceneSource: () => ({ layers: [], hidden: ["hidden"], displayUnits: "mm", lighting: { physicalSun: site }, projection }),
  };
  const scene = readScene(ctx);
  expect(scene.meshes.map(m => m.id)).toEqual(["ordinary", "shed"]);
  expect(scene.bounds).toEqual({ min: [-4,0,0], max: [1,4,8] });
  expect(scene.worldUnits).toBe("m");
  expect(scene.displayUnits).toBe("mm");
  expect(scene.native?.metadata).toMatchObject({ ifc: [{ class: "IfcRoof", storey: "L2" }] });
  expect(Math.abs(scene.sun!.angles.altitude - 73.1878)).toBeLessThan(0.5);
  expect(Math.abs(scene.sun!.angles.bearing - 167.0984)).toBeLessThan(0.5);
  scene.meshes[0].positions[0][0] = 101;
  scene.archPropsMap.ordinary.level = "mutated";
  scene.sun!.site.minutes = 0;
  expect(mesh.positions[0][0]).toBe(0);
  expect(ctx.archPropsMapRef.current.ordinary.level).not.toBe("mutated");
  expect(site.minutes).toBe(720);
});

it("keeps missing physical sun and empty bounds explicit", () => {
  const scene = readScene(context());
  expect(scene.bounds).toBeNull();
  expect(scene.sun).toBeUndefined();
});

it("commits geometry, vectors and new result layer together and respects a refused commit", async () => {
  const commit = vi.fn<PluginCommandContext["commit"]>().mockReturnValueOnce(false).mockReturnValue(true);
  const ctx: PluginCommandContext = { ...context(), commit };
  const mesh = roof("input");
  const manifest = { id: "host-probe", version: "1", name: "Host probe" };
  pluginRegistry.register({ manifest, commands: {
    PlotProbe: ({ host }) => host.publish([mesh], [{
      kind: "Line", points: [{x:0,y:0,z:0},{x:0,y:0,z:1}], closed: false,
    }], "Ray", "Radiation"),
  } });
  try {
    expect(await executePluginCommand(ctx, "PlotProbe")).toBe(false);
    expect(ctx.lastCreatedIdsRef.current).toEqual([]);
    expect(ctx.lastCurveRef.current).toBeNull();
    expect(await executePluginCommand(ctx, "PlotProbe")).toBe(true);
    expect(commit).toHaveBeenCalledTimes(2);
    const patch = commit.mock.calls[1][0];
    expect(patch.layers?.map(l => l.name)).toEqual(["Radiation"]);
    expect(patch.sceneMeshes?.[0].layer).toBe("Radiation");
    expect(patch.sceneCurves?.[0].layer).toBe("Radiation");
    expect(patch.selectedMeshIds).toEqual(ctx.lastCreatedIdsRef.current);
    expect(mesh.layer).toBe("Site");
  } finally {
    pluginRegistry.unregister(manifest.id);
  }
});
