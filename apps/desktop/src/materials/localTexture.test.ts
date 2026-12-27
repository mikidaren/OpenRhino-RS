import { expect, it } from "vitest";
import { pack, unpack } from "../tomoAsset/archive";
import { readTexture, textureId } from "./localTexture";

const png = new Blob([
  Uint8Array.from(
    atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="),
    (c) => c.charCodeAt(0),
  ),
]);

it("keeps stable material IDs and embeds shared images once even without furniture", async () => {
  const original = await readTexture("石材.png", png);
  const renamed = await readTexture("copy.jpg", png);
  expect(renamed.hash).toBe(original.hash);
  const id = textureId(original.hash);
  expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  const project = JSON.stringify({ render_material_id: id });
  const blob = pack(project, [], new Map(), [original, renamed]);
  const result = await unpack(blob);
  expect(await result.project.text()).toEqual(project);
  expect(result.assets.textures).toHaveLength(1);
  const [image] = result.assets.textures;
  expect(image.file.type).toBe("image/png");
  expect(await image.file.arrayBuffer()).toEqual(await png.arrayBuffer());
  expect(textureId((await readTexture(image.name, image.file)).hash)).toBe(id);
  await expect(unpack(blob.slice(0, -1))).rejects.toThrow("Incomplete asset package");
});
it("keeps projects without images readable", async () => {
  const { assets } = await unpack(pack("{}", [], new Map()));
  expect(assets.textures).toEqual([]);
});
it("uses image bytes rather than trusting a renamed file", async () => {
  await expect(readTexture("fake.webp", new Blob(["not an image"], { type: "image/webp" }))).rejects.toThrow(
    "PNG",
  );
});
