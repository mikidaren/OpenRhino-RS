import { describe, it, expect } from "vitest";
import * as THREE from "three";
import { localized, assetMessage, AssetZh } from "./labels";
import { marqueeAssets } from "./marquee";
import { releaseOverrides, releaseDefinition } from "./resources";
import { decode, pose, defaultMount, display } from "./model";
import { Workspace, fullMeshes, visible, releaseProjectionCache } from "./workspace";
import type { Instance } from "./archive";

describe("tomoAssetWorkspaceAudit", () => {
  it("localized and assetMessage are prototype-safe and input-safe", () => {
    expect(localized("__proto__", false)).toBe("__proto__");
    expect(localized("toString", false)).toBe("toString");
    expect(assetMessage("__proto__", true)).toBe("__proto__");
    expect(assetMessage("constructor", true)).toBe("constructor");
    expect(localized(42 as any, false)).toBe(42 as any);
    expect(assetMessage(null as any, true)).toBe(null as any);
  });

  it("marqueeAssets handles non-finite and malformed inputs without throwing", () => {
    const camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 0.1, 20);
    camera.position.z = 10;
    camera.updateMatrixWorld();
    const mesh = new THREE.InstancedMesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial(), 2);
    mesh.setMatrixAt(0, new THREE.Matrix4().makeTranslation(-1, 0, 0));
    mesh.setMatrixAt(1, new THREE.Matrix4().makeTranslation(2, 0, 0));
    const instance: Instance = {
      key: "a",
      family: "a",
      id: "a",
      point: [0, 0, 0],
      angle: 0,
      plane: [0, 0, 0, 1],
      layer: "A",
      scale: 1,
      mount: defaultMount(),
    };
    const objects = new Map<any, any>([[mesh, [instance, instance]]]);
    expect(() => marqueeAssets(objects as any, camera, new THREE.Vector2(NaN, 1), new THREE.Vector2(2, Infinity) as any)).not.toThrow();
    const result = marqueeAssets(objects as any, camera, new THREE.Vector2(NaN, 1), new THREE.Vector2(2, Infinity) as any);
    expect(Array.isArray(result)).toBe(true);
    // malformed map entries
    const bad = new Map<any, any>([[null, null], [mesh, "nope" as any]]);
    expect(() => marqueeAssets(bad as any, camera, new THREE.Vector2(0, 0), new THREE.Vector2(1, 1))).not.toThrow();
    mesh.dispose();
    mesh.geometry.dispose();
    (mesh.material as THREE.Material).dispose();
  });

  it("releaseDefinition and releaseOverrides tolerate arrays and null", () => {
    const root = new THREE.Group();
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(), [new THREE.MeshStandardMaterial(), new THREE.MeshStandardMaterial()]);
    (mesh.material as any[])[0].userData = { tomoAssetOverride: true };
    root.add(mesh);
    const model: any = { root, proxy: root };
    expect(() => releaseDefinition(null as any)).not.toThrow();
    expect(() => releaseOverrides(null as any)).not.toThrow();
    expect(() => releaseDefinition(model)).not.toThrow();
    expect(() => releaseOverrides([mesh])).not.toThrow();
    mesh.geometry.dispose();
    (mesh.material as any[]).forEach((m: any) => m.dispose());
  });

  it("pose sanitizes non-finite values", () => {
    const obj = new THREE.Object3D();
    const instance: any = {
      key: "x",
      family: "x",
      id: "x",
      point: [NaN, Infinity, 4],
      plane: [0, 0, 0, 1],
      angle: NaN,
      scale: 0,
      mount: { base: [1, 2, 3], turn: NaN, size: 0 },
      stretch: [2, NaN, 1],
    };
    const out = pose(obj, instance, 0);
    expect(Number.isFinite(out.position.x)).toBe(true);
    expect(Number.isFinite(out.scale.x)).toBe(true);
  });

  it("decode rejects invalid bytes", async () => {
    await expect(decode(new ArrayBuffer(4))).rejects.toThrow();
    await expect(decode("nope" as any)).rejects.toThrow();
  });

  it("Workspace handles malformed restore and missing loads", async () => {
    const w = new Workspace();
    expect(() => w.restore(null as any)).not.toThrow();
    expect(() => w.restore({ instances: "bad" as any, items: null as any })).not.toThrow();
    expect(w.instances).toEqual([]);
    await expect(w.load("missing")).resolves.toBeUndefined();
    w.select("ghost");
    expect(w.current).toBeUndefined();
    w.transform({ point: [1, 2, 3] } as any, false);
    expect(w.instances).toEqual([]);
  });

  it("Workspace selection and commit prune stale keys", () => {
    const w = new Workspace();
    const inst: Instance = {
      key: "a",
      family: "f",
      id: "i",
      point: [0, 0, 0],
      angle: 0,
      plane: [0, 0, 0, 1],
      layer: "L",
      scale: 1,
      mount: defaultMount(),
    };
    w.commit([inst]);
    w.selection = new Set(["a", "ghost"]);
    w.commit([{ ...inst, key: "b" }]);
    expect([...w.selection]).toEqual([]);
    w.selection = new Set(["b"]);
    expect(w.current?.key).toBe("b");
  });

  it("fullMeshes tolerates malformed context", () => {
    const w = new Workspace();
    expect(fullMeshes(null as any)).toEqual([]);
    const ctx: any = { w, unit: NaN, hidden: null, layer: "L" };
    expect(() => fullMeshes(ctx)).not.toThrow();
    expect(Array.isArray(fullMeshes(ctx))).toBe(true);
  });

  it("visible and releaseProjectionCache tolerate malformed input", () => {
    expect(visible({ w: { instances: null as any }, hidden: null as any } as any)).toEqual([]);
    expect(() => releaseProjectionCache(null as any)).not.toThrow();
  });
});