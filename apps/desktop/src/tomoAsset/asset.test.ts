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

import { CellBatches } from "./batches";
import { indexZones } from "./finishes";
import { textures } from "../materials/textures";
import { Surfaces } from "../render/scene";

function furniture() {
  const root = new T.Group();
  const top = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
  const leg = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
  leg.position.x = 3;
  const other = leg.clone();
  other.position.x = 6;
  root.add(top, leg, other);
  const zones = indexZones([top, leg, other]);
  return { root, proxy: root, zones, dimensions: [7, 1, 1] as [number, number, number], thumb: "" };
}
it("retains unaffected cells and releases the edited instance buffer in a 10,000 chair plan", () => {
  const models = new Map([[id, furniture()]]);
  const items = Array.from({ length: 10000 }, (_, k): Instance => ({
    ...sample,
    key: String(k),
    point: [k % 100, Math.floor(k / 100), 0],
  }));
  const cells = new CellBatches();
  const draws = cells.update(items, models, 1);
  expect(draws).toHaveLength(98);
  const disposed = new Set();
  for (const { object } of draws)
    (object as T.InstancedMesh).addEventListener("dispose", () => disposed.add(object));
  items[0] = { ...items[0], angle: 20 };
  const next = cells.update(items, models, 1);
  expect(disposed.size).toBe(2);
  expect(next.filter((d, j) => draws[j] === d)).toHaveLength(96);
  cells.dispose();
  expect(disposed.size).toBe(98);
});
it("resolves shared parts, picks render zones, and projects a finish at physical scale", async () => {
  const w = new Workspace(),
    model = furniture();
  w.models.set(id, model);
  expect(model.zones).toHaveLength(2);
  const base: Instance = { ...sample, scale: 1, angle: 0, point: [0, 0, 0] };
  w.commit([
    base,
    { ...base, key: "b", point: [10000, 0, 0] },
    { ...base, key: "c", family: "solo", point: [20000, 0, 0] },
  ]);
  const ctx = { w, unit: 0.001, hidden: new Set<string>(), layer: "家具" };
  const before = fullMeshes(ctx);
  w.paint("a", 0, textures[0].id, false);
  const meshes = fullMeshes(ctx);
  expect(meshes[3]).toBe(before[3]);
  expect(meshes[1].material).toBe(before[1].material);
  const scene = new Surfaces();
  const { tiles } = scene.build({ meshes: [], hidden: [], furniture: meshes });
  expect(tiles[0]).toBe(textures[0].slot + 1);
  expect(Math.hypot(tiles[3] - tiles[1], tiles[4] - tiles[2])).toBeCloseTo(1 / textures[0].metres);
  expect(scene.pick(new T.Raycaster(new T.Vector3(3000, 0, 1000), new T.Vector3(0, 0, -1)))).toEqual({
    asset: "a",
    zone: 1,
  });
  w.paint("a", 1, "steel", true);
  const next = fullMeshes(ctx);
  for (const j of [1, 2, 4, 5]) expect((next[j].material as T.MeshStandardMaterial).metalness).toBe(0.96);
  expect(next[7].material).toBe(before[7].material);
  w.paint("a", -1, "glass", false);
  expect(fullMeshes(ctx)[1].material).toMatchObject({ metalness: 0.96 });
  const packed = await unpack(pack("{}", w.instances, library));
  expect(packed.assets.instances).toEqual(w.instances);
  expect(replace(w.instances, w.instances[0], "new", defaultMount(), false)[0].zones).toBeUndefined();
  w.paint("a", 1, "", false);
  expect(fullMeshes(ctx)[1].material).toMatchObject({ transparent: true });
  w.history(false);
  expect(fullMeshes(ctx)[1].material).toMatchObject({ metalness: 0.96 });
  scene.dispose();
});

it("releases projected overrides on hide, edits and project switches without disposing shared buffers", () => {
  const w = new Workspace(),
    model = furniture();
  w.models.set(id, model);
  w.items.set(id, item);
  const ctx = { w, hidden: new Set<string>(), unit: 1, layer: "家具" };
  const a = { ...sample, finish: "steel" };
  w.commit([a, { ...a, key: "b" }]);
  const [first, , , other] = fullMeshes(ctx);
  let released = 0,
    buffers = 0;
  first.geometry.addEventListener("dispose", () => buffers++);
  (first.material as T.Material).addEventListener("dispose", () => released++);
  (other.material as T.Material).addEventListener("dispose", () => released++);
  w.select("a");
  w.command("delete");
  expect([released, buffers]).toEqual([1, 0]);
  expect(fullMeshes(ctx)[0]).toBe(other);
  fullMeshes({ ...ctx, hidden: new Set(["家具"]) });
  expect([released, buffers]).toEqual([2, 0]);
  (fullMeshes(ctx)[0].material as T.Material).addEventListener("dispose", () => released++);
  w.restore();
  expect([released, buffers]).toEqual([3, 1]);
  expect(w.models.size).toBe(0);
});

it("changes only heavy cell geometry during navigation and restores the authored mesh", () => {
  const root = new T.Group(), proxy = new T.Group();
  const full = new T.SphereGeometry(), box = new T.BoxGeometry();
  root.add(new T.Mesh(full));
  proxy.add(new T.Mesh(box));
  const models = new Map([[sample.id, { root, proxy, dimensions: [1,1,1] as [number,number,number], thumb: "" }]]);
  const cells = new CellBatches();
  const items = [sample, { ...sample, key: "second" }];
  const draw = (idle: boolean) => cells.update(items, models, 1, idle)[0].object as T.InstancedMesh;
  expect(draw(true).geometry).toBe(full);
  expect(draw(false).geometry).toBe(box);
  expect(draw(true).geometry).toBe(full);
  cells.dispose();
});
