import { describe, expect, it } from "vitest";
import * as T from "three";
import { textureCoordinates, vertexTint, wrapMode, AssetLayers } from "./appearance";
import { beginBox } from "./box";
import { relocate, rotateSet } from "./group";
import { placement } from "./mounting";
import { scatter, type Site } from "./scatter";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import type { Instance } from "./archive";

const instance = (point: [number, number, number] = [0, 0, 0]): Instance => ({
  key: "k",
  id: "id",
  family: "f",
  layer: "A",
  point,
  plane: [0, 0, 0, 1],
  angle: 0,
  scale: 1,
  mount: { base: [0, 0, 0], turn: 0, size: 1 },
});

describe("tomoAsset scene - appearance", () => {
  it("handles null and array materials", () => {
    const geometry = new T.PlaneGeometry();
    const map = new T.Texture();
    const m = new T.MeshStandardMaterial({ map });
    const mesh = new T.Mesh(geometry, m);
    expect(textureCoordinates(mesh, null as any)).toBeUndefined();
    expect(textureCoordinates(mesh, [m] as any)?.uv).toBe(mesh.geometry.attributes.uv);
    expect(vertexTint(mesh, null as any)).toBeUndefined();
    expect(vertexTint(mesh, [m] as any)).toBeUndefined();
    map.dispose();
    m.dispose();
    geometry.dispose();
  });

  it("sanitizes non-finite vertex tint colors", () => {
    const geometry = new T.PlaneGeometry();
    geometry.setAttribute("color", new T.Float32BufferAttribute([NaN, 0.5, 0.25], 3));
    const m = new T.MeshStandardMaterial({ vertexColors: true });
    const mesh = new T.Mesh(geometry, m);
    const tint = vertexTint(mesh, m);
    expect(tint).toBeTruthy();
    const out = tint!(0, new T.Color(0.3, 0.3, 0.3));
    expect(out.toArray().every(Number.isFinite)).toBe(true);
    geometry.dispose();
    m.dispose();
  });

  it("wraps modes and builds asset layers defensively", () => {
    expect(wrapMode(T.ClampToEdgeWrapping)).toBe(1);
    expect(wrapMode(T.MirroredRepeatWrapping)).toBe(2);
    expect(wrapMode(999 as any)).toBe(0);
    const layers = new AssetLayers();
    layers.begin();
    const t = new T.Texture();
    expect(layers.add(null as any)).toBe(-1);
    expect(layers.add(t)).toBe(0);
    expect(layers.finish()).toBeInstanceOf(Uint8Array);
    t.dispose();
  });
});

describe("tomoAsset scene - box", () => {
  it("does not throw for invalid beginBox input", () => {
    expect(() => beginBox(null as any, "top" as any, null as any)).not.toThrow();
    expect(beginBox(null as any, "top" as any, null as any)).toBeUndefined();
  });
});

describe("tomoAsset scene - group", () => {
  it("relocate handles invalid transforms", () => {
    const mover = relocate(instance([1, 2, 3]), { point: [4, 5, 6], plane: [NaN, 0, 0, 1] });
    const out = mover(instance([1, 2, 3]));
    expect(out.point.every(Number.isFinite)).toBe(true);
  });

  it("rotateSet avoids NaN on empty selection and bad degrees", () => {
    const items = [instance([1, 0, 0]), instance([2, 0, 0])];
    expect(rotateSet(items, new Set(), 90).map((i) => i.point)).toEqual(items.map((i) => i.point));
    expect(rotateSet(items, new Set(["k"]), NaN).map((i) => i.point)).toEqual(items.map((i) => i.point));
    const selected = new Set(["k"]);
    const rotated = rotateSet(items, selected, 90);
    expect(rotated[0].point.every(Number.isFinite)).toBe(true);
  });
});

describe("tomoAsset scene - mounting", () => {
  it("rejects degenerate normals and parallel axes", () => {
    const ray = new T.Ray(new T.Vector3(0, 0, 10), new T.Vector3(0, 0, -1));
    const zeroNormal = () => ({ point: new T.Vector3(0, 0, 0), normal: new T.Vector3(0, 0, 0) });
    expect(placement("surface", ray, WORLD_TOP_CPLANE, zeroNormal)).toBeUndefined();
    const cp = { name: "bad", origin: [0, 0, 0] as [number, number, number], xAxis: [0, 0, 0] as [number, number, number], yAxis: [0, 1, 0] as [number, number, number] };
    expect(placement("workplane", ray, cp as any, () => undefined)).toBeUndefined();
  });

  it("handles reversed and upright mounting", () => {
    const ray = new T.Ray(new T.Vector3(1, -8, 3), new T.Vector3(0, 1, 0));
    const wall = () => ({ point: new T.Vector3(1, 2, 3), normal: ray.direction.clone() });
    const lamp = placement("surface", ray, WORLD_TOP_CPLANE, wall)!;
    expect(lamp.point).toEqual([1, 2, 3]);
    expect(lamp.plane.every(Number.isFinite)).toBe(true);
  });
});

describe("tomoAsset scene - scatter", () => {
  it("does not hang or crash on invalid input", () => {
    const sites: Site[] = [];
    const plan = scatter(sites, 1, { density: 1, spacing: 1, minScale: 0.8, maxScale: 1.2, spin: true, seed: 1, align: false }, []);
    expect(plan.requested).toBe(0);
    expect(plan.samples).toEqual([]);
  });

  it("handles zero unit and infinite density", () => {
    const sites: Site[] = [[new T.Vector3(), new T.Vector3(10, 0, 0)]];
    const plan = scatter(sites, 0, { density: Infinity, spacing: 1, minScale: 0.8, maxScale: 1.2, spin: true, seed: 1, align: false }, []);
    expect(plan.requested).toBe(0);
    expect(plan.samples).toEqual([]);
  });

  it("handles NaN seed and spacing", () => {
    const sites: Site[] = [[new T.Vector3(), new T.Vector3(10, 0, 0)]];
    const plan = scatter(sites, 1, { density: 1, spacing: NaN, minScale: NaN, maxScale: NaN, spin: true, seed: NaN, align: false }, []);
    expect(plan.requested).toBeGreaterThanOrEqual(0);
    for (const s of plan.samples) {
      expect(s.scale).not.toBeNaN();
      expect(s.point.every(Number.isFinite)).toBe(true);
    }
  });

  it("clamps binary search on triangle sites", () => {
    const sites: Site[] = [[new T.Vector3(), new T.Vector3(4, 0, 0), new T.Vector3(0, 4, 0)]];
    const plan = scatter(sites, 1, { density: 100, spacing: 0, minScale: 1, maxScale: 1, spin: false, seed: 2, align: true }, []);
    expect(plan.samples.length).toBeLessThanOrEqual(plan.requested);
    for (const s of plan.samples) expect(s.point.every(Number.isFinite)).toBe(true);
  });
});