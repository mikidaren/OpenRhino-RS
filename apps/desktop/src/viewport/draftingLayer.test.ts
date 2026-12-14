import * as THREE from "three";
import { expect, it, vi } from "vitest";
import { DraftingLayer } from "./draftingLayer";

it("retires each owned resource once, without touching borrowed resources or stale picks", () => {
  vi.stubGlobal("document", { createElement: () => ({ getContext: () => null }) });
  const layer = new DraftingLayer();
  const scene = new THREE.Scene();
  const annotation = { kind: "text" as const, id: "note", value: "门", height: 1, insertion: { x: 0, y: 0, z: 0 } };
  const foreign = new THREE.Sprite(new THREE.SpriteMaterial({map: new THREE.Texture()}));
  const shared = [foreign.geometry, foreign.material, foreign.material.map!].map(r => vi.spyOn(r, "dispose"));
  try {
    let previous: (() => void) | undefined;
    for (let i = 0; i < 4; i++) {
      const release = layer.replace(scene, [annotation], i % 2 ? "note" : null);
      previous?.();
      const group = layer.group!;
      expect(scene.children).toEqual([group]);
      const sprite = group.getObjectByProperty("isSprite", true) as THREE.Sprite;
      expect(sprite.geometry).toBe(foreign.geometry);
      const hit = group.getObjectByProperty("isMesh", true) as THREE.Mesh<THREE.BufferGeometry, THREE.Material>;
      scene.updateMatrixWorld(true);
      const ray = new THREE.Raycaster(new THREE.Vector3(0, 0, 4), new THREE.Vector3(0, 0, -1));
      expect(ray.intersectObject(hit)[0].object.userData.annotationId).toBe("note");
      const owned = [sprite.material, sprite.material.map!, hit.geometry, hit.material].map(r => vi.spyOn(r, "dispose"));
      group.add(foreign);
      if (i % 2) release?.();
      else layer.clear();
      release?.();
      expect(layer.group).toBeNull();
      expect(scene.children).toHaveLength(0);
      for (const spy of owned) expect(spy).toHaveBeenCalledOnce();
      for (const spy of shared) expect(spy).not.toHaveBeenCalled();
      previous = release;
    }
  } finally {
    layer.clear();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  }
});
