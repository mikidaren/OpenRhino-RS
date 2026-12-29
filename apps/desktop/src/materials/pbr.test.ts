import { expect, it } from "vitest";
import { assignPbr, composePbr, directX } from "./pbr";
import { textureId } from "./localTexture";
import { usedFinishes, indexFinishes } from "./finishRecords";
import { pack, unpack } from "../tomoAsset/archive";

const file = (name: string) => ({ name } as File);
it("recognises Poly Haven, ambientCG and Quixel names and prefers OpenGL", () => {
  const maps = assignPbr(["brick_diff_2k.jpg", "Brick004_2K_NormalDX.png", "brick_nor_gl_2k.png",
    "brick_rough_2k.jpg", "brick_4K_Metalness.jpg", "brick_AO_4K.jpg", "brick_Opacity.png"].map(file));
  expect(Object.keys(maps)).toHaveLength(6);
  expect(maps.normal?.name).toBe("brick_nor_gl_2k.png");
  expect(directX(file("T_Concrete_NormalDX.jpg"))).toBe(true);
  expect(assignPbr([file("Floor_2K_BaseColor.png")]).color).toBeDefined();
  const orm = file("Floor_ORM.png");
  expect(assignPbr([orm])).toEqual({ ao: orm, roughness: orm, metallic: orm });
});
it("flips only normal green, packs linear roughness and metal and leaves missing channels neutral", () => {
  const color = () => new Uint8ClampedArray([220,180,90,255]);
  const normal = new Uint8ClampedArray([120,190,240,255]);
  const red = new Uint8ClampedArray([80,0,0,255]);
  const maps = { normal, roughness: red, metallic: red, opacity: red };
  expect([...composePbr(color(), maps, true).detail]).toEqual([120,65,80,168]);
  expect(composePbr(color(), maps, false).detail[1]).toBe(190);
  expect(composePbr(color(), maps, false).masked).toBe(true);
  expect([...composePbr(color(), {}, false).detail]).toEqual([128,128,166,128]);
});
it("deduplicates companion layers across material and instance uses in TSA1", async () => {
  const source = (digit: string) => ({ hash: digit.repeat(64), file: new Blob([digit], { type: "image/png" }), name: digit });
  const color = source("a"), detail = source("b");
  const record = { id: "set", source: textureId(color.hash), pbr: { set: "set", masked: true, detail: textureId(detail.hash) },
    placement: { width: 2, height: 1, angle: 0, origin: [0,0] as [number,number] } };
  const images = new Map([["set", { ...color, pbr: { detail } }]]);
  const records = indexFinishes([record], [color, detail]);
  const used = usedFinishes(records, images, [{ render_material_id: "set" }], [{ finish: "set" }]);
  const { assets } = await unpack(pack("{}", [], new Map(), used.textures, used.finishes));
  expect(assets.textures).toHaveLength(2);
  expect(assets.finishes).toEqual([record]);
});
