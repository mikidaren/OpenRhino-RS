import { expect, it } from "vitest";
import { treeSmall02 } from "./builtinTrees";
import { defaultMount } from "./model";
import { Workspace } from "./workspace";
import { localized } from "./labels";
import { pack, unpack, type Instance } from "./archive";

async function assetBytes() {
  const fs: string = "node:fs/promises";
  const { readFile }: {readFile(path: string): Promise<Uint8Array>} = await import(/* @vite-ignore */ fs);
  return Uint8Array.from(await readFile(`public/tomo-assets/${treeSmall02.slug}.glb`));
}
async function sha(bytes: Uint8Array) {
  const module: string = "node:crypto";
  const { createHash } = await import(/* @vite-ignore */ module);
  return createHash("sha256").update(bytes).digest("hex");
}

it("keeps the verified CC0 street tree self-contained, scaled and alpha-masked below the interactive proxy threshold", async () => {
  const bytes = await assetBytes(), view = new DataView(bytes.buffer);
  expect(view.getUint32(0, true)).toBe(0x46546c67);
  expect(view.getUint32(4, true)).toBe(2);
  expect(view.getUint32(8, true)).toBe(bytes.length);
  expect(bytes.length).toBe(4634188);
  expect(await sha(bytes)).toBe(treeSmall02.id);
  const gltf = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + view.getUint32(12, true))));
  expect(gltf.asset.copyright).toContain("Rico Cilliers / Poly Haven · CC0 1.0");
  expect([...gltf.images, ...gltf.buffers].some((r) => r.uri)).toBe(false);
  const leaf = gltf.materials.find((m: {name: string}) => m.name === "tree_small_02_leaves");
  expect(leaf.alphaMode).toBe("MASK");
  expect(leaf.alphaCutoff).toBe(0.5);
  expect(leaf.pbrMetallicRoughness.baseColorTexture).toBeDefined();
  expect(leaf.pbrMetallicRoughness.metallicRoughnessTexture).toBeDefined();
  expect(leaf.normalTexture).toBeDefined();
  const branch = gltf.materials.find((m: {name: string}) => m.name === "tree_small_02_branches");
  expect(branch.pbrMetallicRoughness.baseColorTexture.texCoord).toBe(1);
  const primitives = gltf.meshes.flatMap((m: {primitives: unknown[]}) => m.primitives);
  const positions = primitives.map((p: {attributes: {POSITION: number}}) => gltf.accessors[p.attributes.POSITION]);
  expect(positions.reduce((sum: number, p: {count: number}) => sum + p.count, 0)).toBe(77827);
  expect(primitives.reduce((sum: number, p: {indices: number}) => sum + gltf.accessors[p.indices].count/3, 0)).toBe(29703);
  const yMin = Math.min(...positions.map((p: {min: number[]}) => p.min[1]));
  const yMax = Math.max(...positions.map((p: {max: number[]}) => p.max[1]));
  expect(yMax-yMin).toBeCloseTo(4.55131, 5);
});

it("uses a content-addressed root mount without changing other assets or overriding explicit mount edits", () => {
  const w = new Workspace();
  expect(defaultMount()).toEqual({turn: 0, size: 1, base: [0,0,0]});
  w.focus = treeSmall02.id;
  expect(w.mount.base).toEqual(treeSmall02.root);
  expect(defaultMount(treeSmall02.id).base).not.toBe(defaultMount(treeSmall02.id).base);
  const custom = {turn: 12, size: 2, base: [1, 2, 3] as [number,number,number]};
  w.mounts.set(treeSmall02.id, custom);
  expect(w.mount).toEqual(custom);
  w.mounts.set(treeSmall02.id, defaultMount(treeSmall02.id));
  expect(w.mount.base).toEqual(treeSmall02.root);
  w.focus = "chair";
  expect(w.mount.base).toEqual([0,0,0]);
  expect(localized(treeSmall02.name,false)).toBe("Tree Small 02 · Textured broadleaf tree");
  expect(localized(treeSmall02.name,true)).toBe(treeSmall02.name);
});

it("packs two independently mounted trees using one real embedded GLB and preserves both instances", async () => {
  const bytes = await assetBytes();
  const file = new Blob([bytes]);
  const item = { id: treeSmall02.id, name: treeSmall02.name, folder: treeSmall02.folder, favorite: false, file };
  const a: Instance = { key: "tree-a", id: item.id, family: item.id, layer: "Plants", point: [1,2,0], angle: 30, scale: 1, plane: [0,0,0,1], mount: defaultMount(item.id) };
  const b: Instance = {...a, key: "tree-b", point: [5,2,0], angle: -42, scale: 0.9};
  const {project, assets} = await unpack(pack('native project payload', [a,b], new Map([[item.id,item]])));
  expect(await project.text()).toBe('native project payload');
  expect(assets.instances).toEqual([a,b]);
  expect(assets.items).toHaveLength(1);
  expect(await sha(new Uint8Array(await assets.items[0].file.arrayBuffer()))).toBe(item.id);
});
