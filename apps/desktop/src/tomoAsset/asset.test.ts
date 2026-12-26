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
