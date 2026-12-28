import { afterEach, expect, it } from "vitest";
import { MeshStandardMaterial } from "three";
import { planExactDocumentEditV2 } from "../app/exactDocumentEditV2";
import { nativeFinish, projectFinish } from "../app/nativeMaterials";
import { assetFiles } from "../tomoAsset/host";
import { Workspace } from "../tomoAsset/workspace";
import { unpack } from "../tomoAsset/archive";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { applyEmission, restoreEmission } from "./emission";

afterEach(() => restoreEmission([]));

it("retains HDR multipliers by native material ID and packages only the current document", async () => {
  const base = { name: "Light strip", color: "#191919", materialId: "default" as const };
  const orange = { color: "#ff8033", strength: 8 };
  const first = nativeFinish({ ...base, emission: orange });
  const second = nativeFinish({ ...base, emission: { ...orange, strength: 16 } });
  const unlit = nativeFinish({ ...base, emission: { ...orange, strength: 0 } });
  expect(first.emission).toEqual([255, 128, 51, 0]);
  expect(unlit.emission).toEqual([0, 0, 0, 0]);
  expect(projectFinish(first).emission).toEqual(orange);
  let materials = [second, unlit];
  const view: KernelReadProjectionV2 = {
    documentId: "room", revision: 0, caches: [], unavailable: [], undoDepth: 0, redoDepth: 0,
  };
  const graph = planExactDocumentEditV2(view, [])!.graph;
  const workspace = new Workspace(undefined, () => ({ ...view, documentGraph: { ...graph, materials } }));
  expect(assetFiles(workspace, () => "Interior").packaged()).toBe(true);
  const { project, assets } = await unpack(workspace.resources("checkpoint")!);
  expect(await project.text()).toBe("checkpoint");
  expect(assets.emission).toEqual([{ material: second.id, strength: 16 }]);
  workspace.restore(assets);
  expect(projectFinish(second).emission?.strength).toBe(16);
  expect(projectFinish(first).emission?.strength).toBe(1);
  const surface = new MeshStandardMaterial();
  applyEmission(surface, second);
  expect(surface.emissiveIntensity).toBe(16);
  expect(surface.emissive.g).toBeCloseTo(0.21586);
  surface.dispose();

  materials = [];
  workspace.restore();
  expect(workspace.resources("{}")).toBeUndefined();
  expect(projectFinish(second).emission?.strength).toBe(1);
});
