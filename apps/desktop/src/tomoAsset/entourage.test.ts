import { Box3, Mesh, Vector3 } from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { expect, it } from "vitest";
import { indexZones } from "./finishes";

it.each([
  ["walker", 1.77, 4],
  ["linden", 6.2, 4],
  ["hedge", 0.89, 3],
  ["tour", 1.46, 6],
  ["loft", 0.86, 3],
] as const)("loads %s at architectural scale with editable material zones", async (slug, height, count) => {
  const fs: string = "node:fs/promises";
  const { readFile }: { readFile(path: string): Promise<Uint8Array> } = await import(/* @vite-ignore */ fs);
  const data = await readFile(`public/tomo-assets/${slug}.glb`);
  expect(data.length).toBeLessThan(48 * 1024);
  const gltf = await new GLTFLoader().parseAsync(Uint8Array.from(data).buffer, "");
  const size = new Box3().setFromObject(gltf.scene).getSize(new Vector3());
  expect(size.y).toBeCloseTo(height, 1);
  const meshes: Mesh[] = [];
  gltf.scene.traverse((o) => {
    if (o instanceof Mesh) meshes.push(o);
  });
  expect(indexZones(meshes)).toHaveLength(count);
  for (const mesh of meshes) {
    mesh.geometry.dispose();
    for (const m of [mesh.material].flat()) m.dispose();
  }
});
