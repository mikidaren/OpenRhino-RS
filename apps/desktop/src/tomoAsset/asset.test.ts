import { describe, it, expect } from "vitest";
import { pack, replace, unpack, type Instance } from "./archive";
import { Workspace, fullMeshes } from "./workspace";
import { defaultMount } from "./model";
import * as T from "three";
const id = "1".repeat(64);
const sample: Instance = {
  key: "a",
  family: id,
  id,
  angle: 30,
  scale: 2,
  point: [10, 5, 4],
  plane: [0, 0, 0, 1],
  layer: "家具",
  mount: defaultMount(),
};
const item = { file: new Blob([new Uint8Array(300)]), id, name: "椅子", folder: "室内", favorite: true };
const library = new Map([
  [id, item],
  ["unused", { ...item, id: "unused" }],
]);
describe("TOMO Asset", () => {
  it("packs a shared payload once, preserves unicode project and omits unused files", async () => {
    const list = Array.from({ length: 10 }, (_, i) => ({ ...sample, key: String(i) }));
    const result = await unpack(pack("室内", list, library));
    expect(await result.project.text()).toBe("室内");
    expect(result.assets.instances).toEqual(list);
    expect(result.assets.items).toHaveLength(1);
    expect(result.assets.items[0].file.size).toBe(300);
  });
  it("rejects truncated resources and missing bindings", async () => {
    const blob = pack("{}", [sample], library);
    await expect(unpack(blob.slice(0, -1))).rejects.toThrow();
    await expect(unpack(pack("{}", [sample, sample], library))).rejects.toThrow();
  });
  it("replaces a family without disturbing unique instances or overrides", () => {
    const second = { ...sample, key: "b", angle: 40, color: "#227733" };
    const third = { ...sample, key: "c", family: "unique" };
    const list = [sample, second, third];
    const next = replace(list, sample, "x", defaultMount(), true);
    expect(next[1]).toEqual({ ...second, id: "x", family: "x" });
    expect(next[2]).toBe(third);
    expect(replace(list, sample, "x", defaultMount(), false)[1]).toBe(second);
  });
  it("uses full shared geometry and model units for rendering, honoring layer visibility and history", () => {
    const w = new Workspace(),
      root = new T.Group(),
      geometry = new T.BoxGeometry();
    root.add(new T.Mesh(geometry, new T.MeshStandardMaterial()));
    w.models.set(id, { root, proxy: new T.Group(), dimensions: [1, 1, 1], thumb: "" });
    w.commit([sample, { ...sample, key: "b" }]);
    const ctx = { w, unit: 0.001, layer: "家具", hidden: new Set<string>() };
    const meshes = fullMeshes(ctx);
    expect(meshes.map((m) => m.geometry === geometry)).toEqual([true, true]);
    expect(new T.Vector3().setFromMatrixScale(meshes[0].matrixWorld).x).toBeCloseTo(2000);
    w.select("a");
    w.edit({ color: "#ab2211" });
    expect(fullMeshes(ctx)[0].material).not.toBe(meshes[0].material);
    w.history(false);
    expect(fullMeshes(ctx)[0].material).toBe(meshes[0].material);
    ctx.hidden.add("家具");
    expect(fullMeshes(ctx)).toEqual([]);
  });
});
it("keeps a 65 MiB payload outside the native document byte budget", async () => {
  const chunk = new Blob([new Uint8Array(1024 * 1024)]);
  const file = new Blob(Array(65).fill(chunk));
  const result = await unpack(pack("{}", [sample], new Map([[id, { ...item, file }]])));
  expect(result.project.size).toBe(2);
  expect(result.assets.items[0].file.size).toBe(65 * 1024 * 1024);
});

import { batch } from "./batches";
import { createVff } from "openskp";
import { sketchUpAsset } from "./skp";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";

it("imports repeated SketchUp parts at physical size without flattening component occurrences", async () => {
  const b = createVff();
  const panel = b.addComponentDefinition("Panel", (d) => {
    d.addFace([
      [0, 0, 0],
      [10, 0, 0],
      [0, 0, 30],
    ]);
  });
  b.addInstance(panel, { translation: [0, 0, 0] });
  b.addInstance(panel, { translation: [20, 0, 0] });
  const { scene } = await new GLTFLoader().parseAsync(sketchUpAsset(b.toBytes()), "");
  const size = new T.Box3().setFromObject(scene).getSize(new T.Vector3());
  expect(size.x).toBeCloseTo(0.762);
  expect(size.y).toBeCloseTo(0.762);
  const shapes: T.BufferGeometry[] = [];
  scene.traverse((o) => {
    if (o instanceof T.Mesh) shapes.push(o.geometry);
  });
  expect(shapes).toHaveLength(4); // front and back for each panel
  expect(shapes[0]).toBe(shapes[2]);
  expect(shapes[1]).toBe(shapes[3]);
});
it("batches a thousand occurrences, resolving a ray hit to one owner", () => {
  const root = new T.Group(),
    material = new T.MeshStandardMaterial();
  root.add(new T.Mesh(new T.BoxGeometry(), material));
  const model = { root, proxy: root, dimensions: [1, 1, 1] as [number, number, number], thumb: "" };
  const items = Array.from({ length: 1000 }, (_, k): Instance => ({
    ...sample,
    key: String(k),
    angle: 0,
    scale: 1,
    point: [k * 3, 0, 0],
  }));
  const draws = batch(model, items, 1);
  expect(draws).toHaveLength(1);
  const { object, owners } = draws[0];
  expect(object).toBeInstanceOf(T.InstancedMesh);
  const hit = new T.Raycaster(new T.Vector3(1200, 0, 4), new T.Vector3(0, 0, -1)).intersectObject(object)[0];
  expect(owners[hit.instanceId!]).toBe(items[400]);
  material.transparent = true;
  expect(batch(model, items.slice(0, 2), 1)).toHaveLength(2);
});
it("copies a stretched item and undoes its local row as one operation up to the next CAD edit", async () => {
  let revision = 1;
  const w = new Workspace(() => revision);
  w.restore({ items: [item], instances: [{ ...sample, angle: 90 }] });
  w.select(sample.key);
  w.transform({ stretch: [2, 1, 1] }, true);
  expect(w.instances[0]).not.toHaveProperty("stretch");
  expect(w.current?.key).not.toBe(sample.key);
  w.line(5, 200);
  expect(w.instances).toHaveLength(6);
  expect(w.instances[5].point[1]).toBeCloseTo(805);
  expect((await unpack(pack("{}", w.instances, library))).assets.instances).toEqual(w.instances);
  expect(w.undoLatest(false)).toBe(true);
  expect(w.instances).toHaveLength(2);
  expect(w.undoLatest(true)).toBe(true);
  revision++;
  expect(w.undoLatest(false)).toBe(false);
  expect(w.instances).toHaveLength(6);
});
