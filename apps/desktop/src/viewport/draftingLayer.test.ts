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

it("keeps the CPU-only hit sphere raycast-equivalent along every axis", () => {
  vi.stubGlobal("document", { createElement: () => ({ getContext: () => null }) });
  const layer = new DraftingLayer();
  const scene = new THREE.Scene();
  const anchor = new THREE.Vector3(7, 12, 3);
  try {
    layer.replace(scene, [{
      kind: "text", id: "placed note", value: "Match", height: 1.4,
      insertion: { x: anchor.x, y: anchor.y, z: anchor.z },
    }], "placed note");
    scene.updateMatrixWorld(true);
    const hit = layer.group!.getObjectByProperty("isMesh", true) as THREE.Mesh<THREE.SphereGeometry, THREE.MeshBasicMaterial>;
    const sprite = layer.group!.getObjectByProperty("isSprite", true) as THREE.Sprite;
    expect(sprite.material.visible).toBe(true);
    expect(hit.visible).toBe(false);
    expect(hit.material.visible).toBe(false);
    expect(hit.geometry.parameters).toMatchObject({ radius: 0.9, widthSegments: 10, heightSegments: 8 });
    expect(hit.position.toArray()).toEqual(anchor.toArray());
    expect(hit.layers.mask).toBe(1);
    expect(hit.userData).toMatchObject({ annotationId: "placed note", isHitHelper: true });

    for (const offset of [
      new THREE.Vector3(4, .21, .38), new THREE.Vector3(-.19, -4, .4), new THREE.Vector3(.33, -.4, 4),
    ]) {
      const view = new THREE.Raycaster(anchor.clone().add(offset), offset.clone().normalize().negate());
      hit.visible = true; // Legacy material-only visibility.
      const expected = view.intersectObject(hit).map(({ distance, point, faceIndex }) => ({ distance, point, faceIndex }));
      hit.visible = false;
      const actual = view.intersectObject(hit);
      expect(expected.length).toBeGreaterThan(0);
      expect(actual.map(({ distance, point, faceIndex }) => ({ distance, point, faceIndex }))).toEqual(expected);
      expect(actual[0].object.userData.annotationId).toBe("placed note");
    }
    const otherLayer = new THREE.Raycaster(anchor.clone().add(new THREE.Vector3(0, 0, 4)), new THREE.Vector3(0, 0, -1));
    otherLayer.layers.set(1);
    expect(otherLayer.intersectObject(hit)).toEqual([]);
  } finally {
    layer.clear();
    vi.unstubAllGlobals();
  }
});
