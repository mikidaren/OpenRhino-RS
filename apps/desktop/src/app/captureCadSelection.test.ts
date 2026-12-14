import { expect, it } from "vitest";
import { captureCadSelection, sameCadSelection } from "./captureCadSelection";

const inputs = () => ({
  source: [{id:"boundary",x:0},{id:"lip",x:6}],
  curveIds: ["boundary","lip"], meshIds: [] as string[], layer: "Grade", units: "mm",
});
it("rejects a different document with the same ordered IDs after an asynchronous load", async () => {
  let scene = inputs();
  const current = captureCadSelection(() => scene);
  const load = Promise.resolve().then(current);
  scene = inputs();
  scene.source[1].x += 100;
  expect(await load).toBe(false);
});
it("accepts equivalent selection arrays for an unchanged source", () => {
  const scene = inputs();
  const current = captureCadSelection(() => scene);
  scene.curveIds = [...scene.curveIds];
  expect(current()).toBe(true);
});
it("does not reinterpret a pending 450 mm depth as 450 m after a unit change", async () => {
  const scene = inputs();
  const current = captureCadSelection(() => scene);
  let writes = 0;
  const pending = Promise.resolve().then(() => { if (current()) writes++; });
  scene.units = "m";
  await pending;
  expect(writes).toBe(0);
});
it("snapshots ordered IDs and destination settings, including in-place edits", () => {
  const scene = inputs();
  const current = captureCadSelection(() => scene);
  scene.curveIds.reverse();
  expect(current()).toBe(false);
  scene.curveIds.reverse();
  scene.meshIds.push("other");
  expect(current()).toBe(false);
  scene.meshIds.pop();
  scene.layer = "Unrelated";
  expect(current()).toBe(false);
});

it("ignores a repeated filter only when both ordered ID lists are identical", () => {
  const meshes = ["slab", "threshold"], curves = ["roof", "eave"];
  expect(sameCadSelection(meshes, curves, [...meshes], [...curves])).toBe(true);
  expect(sameCadSelection(meshes, curves, [...meshes].reverse(), curves)).toBe(false);
  expect(sameCadSelection(meshes, curves, meshes, [...curves].reverse())).toBe(false);
  expect(sameCadSelection(meshes, curves, ["slab", "beam"], curves)).toBe(false);
  expect(sameCadSelection(meshes, curves, meshes, [])).toBe(false);
  expect(sameCadSelection([], [], [], [])).toBe(true);
});
