import { it, expect } from "vitest";
import { pack, unpack, type Instance } from "../tomoAsset/archive";
import { textures } from "./textures";
import { indexFinishes, usedFinishes, type FinishRecord } from "./finishRecords";
import { textureId } from "./localTexture";

const hash = "a".repeat(64);
const image = { hash, name: "石材.webp", file: new Blob(["shared"], { type: "image/webp" }) };
const source = textureId(hash);
const wall: FinishRecord = {
  id: crypto.randomUUID(),
  source,
  placement: { width: 0.5, height: 1, origin: [-1, 2], angle: 0 },
};
const sill: FinishRecord = {
  id: crypto.randomUUID(),
  source,
  placement: { ...wall.placement, width: 0.8, angle: Math.PI / 2, flipU: true },
};
const chair: FinishRecord = {
  id: crypto.randomUUID(),
  source: textures[0].id,
  placement: { ...wall.placement, flipV: true },
};
const images = new Map([[source, image]]);
const records = indexFinishes([wall, sill, chair], images.values());
const id = "b".repeat(64);
const instance: Instance = {
  id,
  key: "a",
  family: id,
  layer: "家具",
  point: [0, 0, 0],
  plane: [0, 0, 0, 1],
  angle: 0,
  scale: 1,
  mount: { base: [0, 0, 0], turn: 0, size: 1 },
  finish: chair.id,
  zones: { 2: sill.id },
};
const furniture = new Map([
  [id, { id, name: "chair", favorite: false, file: new Blob([new Uint8Array(48)]), folder: "" }],
]);

it("keeps material, whole-instance and zone references independent while sharing one image", async () => {
  const materials = [{ render_material_id: wall.id }, { render_material_id: source }];
  const used = usedFinishes(records, images, materials, [instance]);
  const data = pack(JSON.stringify(materials), [instance], furniture, used.textures, used.finishes);
  const { assets, project } = await unpack(data);
  expect(assets.textures).toHaveLength(1);
  expect(await assets.textures[0].file.text()).toBe("shared");
  const reopened = indexFinishes(assets.finishes, assets.textures);
  expect(reopened.get(JSON.parse(await project.text())[0].render_material_id)).toEqual(wall);
  expect(reopened.get(assets.instances[0].finish!)).toEqual(chair);
  expect(reopened.get(assets.instances[0].zones![2])).toEqual(sill);
});

it("writes only the current binding, retaining the previous choice for undo", async () => {
  for (const current of [wall, sill, wall, chair]) {
    const used = usedFinishes(records, images, [{ render_material_id: current.id }], []);
    const { assets } = await unpack(pack("{}", [], new Map(), used.textures, used.finishes));
    expect(assets.finishes).toEqual([current]);
    expect(assets.textures).toHaveLength(current === chair ? 0 : 1);
  }
  expect(usedFinishes(records, images, [], [])).toEqual({ textures: [], finishes: [], responses: [] });
});

it("omits the optional field for old projects and rejects broken bindings", async () => {
  const old = pack("{}", [], new Map());
  expect(await old.text()).not.toContain("finishes");
  expect((await unpack(old)).assets.finishes).toEqual([]);
  expect(() => pack("{}", [], new Map(), [], [wall])).toThrow("Missing finish image");
  expect(() => indexFinishes([wall, wall], [image])).toThrow("Invalid finish ID");
  expect(() => indexFinishes([{ ...wall, placement: { ...wall.placement, width: 0 } }], [image])).toThrow(
    "Invalid finish placement",
  );
});
