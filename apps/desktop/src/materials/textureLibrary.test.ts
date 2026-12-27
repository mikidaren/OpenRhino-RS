import { Workspace } from "../tomoAsset/workspace";
import { unpack } from "../tomoAsset/archive";
import { textureId } from "./localTexture";
import { activeTextures, textureById, textures } from "./textures";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";

import { expect, it } from "vitest";
import { TextureLibrary } from "./textureLibrary";

const image = (id: string) => ({
  id,
  name: "墙面.png",
  hash: id.repeat(64),
  width: 20,
  height: 10,
  thumb: "",
  file: new Blob([id]),
});

it("packages only referenced images, including furniture finishes and per-zone overrides", () => {
  const lib = new TextureLibrary();
  const [wall, oak, tile, unused] = ["1", "2", "3", "4"].map(image);
  lib.restore([wall, oak, tile, unused]);
  expect(
    lib.used(
      [{ render_material_id: wall.id }, { render_material_id: null }, { render_material_id: "builtin" }],
      [{ finish: oak.id, zones: { 0: tile.id, 1: wall.id } }, { finish: oak.id }, { finish: "#112233" }],
    ),
  ).toEqual([wall, oak, tile]);
  expect(lib.used([], [])).toEqual([]);
});

it("replaces project textures as one snapshot without writing them into the local library", () => {
  const lib = new TextureLibrary();
  const events: string[][] = [];
  const off = lib.subscribe(() => events.push([...lib.snapshot().keys()]));
  lib.restore([image("1"), image("2")]);
  const first = lib.snapshot();
  lib.restore([image("3")]);
  expect(lib.isLocal("3")).toBe(false);
  expect(first.size).toBe(2);
  off();
  lib.restore([]);
  expect(events).toEqual([["1", "2"], ["3"]]);
  expect(lib.snapshot().size).toBe(0);
});

it("saves a texture-only document, restores its render slot and releases it on New", async () => {
  const hash = "a".repeat(64);
  const id = textureId(hash);
  const current = {
    documentGraph: { status: "ready", materials: [{ render_material_id: id }] },
  } as unknown as KernelReadProjectionV2;
  const workspace = new Workspace(
    () => 0,
    () => current,
  );
  const source = { hash, name: "石.png", file: new Blob(["stone"], { type: "image/png" }) };
  workspace.restore({ items: [], instances: [], textures: [source] });
  const { assets } = await unpack(workspace.resources("test")!);
  expect(assets.instances).toEqual([]);
  expect(assets.textures).toHaveLength(1);
  expect(await assets.textures[0].file.text()).toBe("stone");
  workspace.restore(assets);
  const tile = textureById(id);
  expect(tile?.slot).toBe(textures.length);
  expect(textureById(id)).toBe(tile);
  expect(activeTextures()).toHaveLength(1);
  workspace.restore();
  expect(activeTextures()).toEqual([]);
  expect(textureById(id)).toBeUndefined();
  expect(workspace.resources("test")).toBeUndefined();
});
