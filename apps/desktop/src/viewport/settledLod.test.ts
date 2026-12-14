import { expect, it, vi } from "vitest";
import * as THREE from "three";
import { applySceneLodAndCulling, QUALITY_PRESETS } from "./graphicsQuality";
import { createSettledLodGate } from "./settledLod";

it("avoids idle model walks, then wakes for movement and restores selected detail", () => {
  const take = createSettledLodGate();
  const model = new THREE.Group();
  const mesh = new THREE.Mesh(new THREE.BoxGeometry());
  mesh.userData.meshId = "roof";
  mesh.castShadow = true;
  model.add(mesh);
  const walks = vi.spyOn(model, "traverse");
  const camera = new THREE.PerspectiveCamera(50, 1, 0.1, 1000);
  camera.position.z = 5;
  const settings = { ...QUALITY_PRESETS.medium };
  const key = {};
  const run = (now: number, selected: string[] = []) => {
    if (take(now, selected.length ? undefined : key, camera, 600, settings))
      applySceneLodAndCulling(model, camera, 600, settings, new Set(selected));
  };
  for (let t = 0; t < 1000; t += 125) run(t);
  expect(walks).toHaveBeenCalledTimes(1);
  run(1000);
  expect(walks).toHaveBeenCalledTimes(2);
  camera.position.z = 100;
  run(1125);
  expect(mesh.castShadow).toBe(false);
  run(1250, ["roof"]);
  expect(mesh.castShadow).toBe(true);
  run(1375);
  expect(mesh.castShadow).toBe(false);
  camera.position.x = 500;
  run(1500);
  expect(mesh.visible).toBe(false);
  settings.lodEnabled = false;
  run(1625);
  expect(mesh.visible).toBe(true);
  expect(mesh.castShadow).toBe(true);
});

it("wakes for rebuild, zoom, resize, quality change and forced post-orbit passes", () => {
  const take = createSettledLodGate();
  const camera = new THREE.OrthographicCamera();
  const settings = { ...QUALITY_PRESETS.medium };
  const key = {};
  expect(take(0, {}, camera, 600, settings)).toBe(true);
  expect(take(125, key, camera, 600, settings)).toBe(true);
  expect(take(250, key, camera, 600, settings)).toBe(false);
  camera.zoom = 2;
  camera.updateProjectionMatrix();
  expect(take(375, key, camera, 600, settings)).toBe(true);
  expect(take(500, key, camera, 800, settings)).toBe(true);
  settings.lodEdgeCullPx++;
  expect(take(625, key, camera, 800, settings)).toBe(true);
  expect(take(750, undefined, camera, 800, settings)).toBe(true);
  expect(take(875, key, camera, 800, settings)).toBe(true);
});
