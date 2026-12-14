import { expect, it } from "vitest";
import { selectedRenderMeshes } from "./selectedRender";

it("preserves render order and references, including repeated IDs but not absent meshes", () => {
  const meshes = [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "a" }];
  const result = selectedRenderMeshes(meshes, Object.freeze(["c", "missing", "a", "c"]));
  expect(result).toHaveLength(3);
  [0, 2, 3].forEach((index, i) => expect(result[i]).toBe(meshes[index]));
  expect(selectedRenderMeshes(meshes, ["a"])).toEqual([meshes[0], meshes[3]]);
  expect(selectedRenderMeshes(meshes, [])).toEqual([]);
});

it("reads imported selection IDs linearly when the entire batch is selected", () => {
  const meshes = Array.from({ length: 512 }, (_, i) => ({ id: "imported-" + i }));
  let reads = 0;
  const ids = new Proxy(meshes.map(m => m.id), {
    get(target, key, receiver) {
      if (typeof key === "string" && /^\d+$/.test(key)) reads++;
      return Reflect.get(target, key, receiver);
    },
  });
  expect(selectedRenderMeshes(meshes, ids)).toEqual(meshes);
  expect(reads).toBeLessThanOrEqual(2 * meshes.length);
});
