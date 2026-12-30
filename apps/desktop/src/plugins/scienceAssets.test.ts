import { expect, it } from "vitest";
import { Group, Mesh, MeshStandardMaterial, PlaneGeometry, Float32BufferAttribute } from "three";
import { Workspace } from "../tomoAsset/workspace";
import { appendAssets } from "./scienceAssets";
import { packTriangles } from "./science";
import { readScene, type SceneSource } from "./scene";
import { context } from "../__tests__/pluginCommandProbe";
import { experimentManifest } from "./experiment";

function fixture() {
  const assets = new Workspace();
  const root = new Group();
  const plane = new PlaneGeometry(2, 2);
  plane.setAttribute("color", new Float32BufferAttribute([
    1,1,1,0, 1,1,1,0.5, 1,1,1,1, 1,1,1,1,
  ], 4));
  root.add(new Mesh(plane, new MeshStandardMaterial({ alphaTest: 0.4, vertexColors: true })));
  assets.models.set("crown", { root, proxy: new Group(), dimensions: [2,2,0], thumb: "" });
  for (const layer of ["Trees","Trees","Ground","Hidden"]) {
    const i = assets.instances.length;
    assets.instances.push({ key: String(i), id: "crown", family: "canopy", layer,
      point: [10*i,0,3], angle: 0, plane: [0,0,0,1], scale: 1, mount: { size: 1, turn: 0, base: [0,0,0] } });
  }
  const source: SceneSource = { assets, layers: [
    { name: "Hidden", color: [0,0,0], layerHidden: { meshIds: [], curveIds: [] } },
  ], hidden: [], displayUnits: "m", lighting: {} };
  return { assets, source };
}

const layers = { vegetation: "Trees", ground: "Ground" };

it("shares full detail within a class, preserves the ordinary prefix and aligns alpha masks", async () => {
  const { source } = fixture();
  const prefix = packTriangles([{ id: "base", name: "", layer: "", color: [0,0,0],
    indices: [0,1,2], positions: [[0,0,0],[0,1,0],[1,0,0]], normals: [], edges: [],
  }], ["building"]);
  const result = await appendAssets(prefix, source, layers);
  expect(result.assets).toEqual({ instances: 3, sourceFaces: 4, placedFaces: 6, masked: true });
  expect([...result.labels]).toEqual([2,1,1,3,3]);
  expect([...result.owners]).toEqual([0, 0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff]);
  expect([...result.placements.slice(0,4)]).toEqual([3,6,2,1]);
  expect([...result.placements.slice(36,40)]).toEqual([9,6,1,1]);
  expect(result.placements[32]).toBe(10);
  expect(result.mask!.tiles.slice(0,13).every(n => n === 0)).toBe(true);
  expect(result.mask!.tiles[22]).toBeCloseTo(0.4);
  expect([...result.mask!.tiles.slice(23,26)]).toEqual([0,1,0.5]);
  expect(result.mask!.maps.length).toBe(0);
  expect(result.vertices.length).toBe(5*36);
});

it("reports unloaded visible definitions instead of silently increasing sky exposure", async () => {
  const { source, assets } = fixture();
  assets.models.clear();
  await expect(appendAssets(packTriangles([],[]), source, layers)).rejects.toThrow("Asset not loaded");
});

it("records only detached visible instance poses and units in the experiment manifest", () => {
  const { source, assets } = fixture();
  source.displayUnits = "cm";
  const scene = readScene({ ...context(), sceneSource: () => source });
  assets.instances[0].point[2] = 9;
  const result = experimentManifest({ id: "test", name: "test", version: "1" },
    { name: "ViewFactors", parameters: {}, options: {} }, { scene, seed: 0, algorithmVersion: "1" });
  expect(result.scene.assetInstances).toHaveLength(3);
  expect(result.scene.assetInstances?.[0].point).toEqual([0,0,3]);
  expect(result.scene.displayUnits).toBe("cm");
});
