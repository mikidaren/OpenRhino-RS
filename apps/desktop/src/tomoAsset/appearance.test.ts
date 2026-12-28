import { expect, it } from "vitest";
import * as T from "three";
import { textureCoordinates, vertexTint, wrapMode } from "./appearance";

it("keeps the selected GLB UV channel and transforms unwrapped coordinates", () => {
  const geometry = new T.PlaneGeometry();
  const uv1 = new T.Float32BufferAttribute([0, 0, 2, 1, -0.25, 1.1, 1, 1], 2);
  geometry.setAttribute("uv1", uv1);
  const map = new T.Texture();
  map.channel = 1;
  map.repeat.set(2, 3);
  map.offset.set(0.25, -0.2);
  map.wrapS = T.MirroredRepeatWrapping;
  const m = new T.MeshStandardMaterial({ map, vertexColors: true });
  const o = new T.Mesh(geometry, m);
  const coords = textureCoordinates(o, m)!;
  expect(coords.uv).toBe(uv1);
  expect(new T.Vector2(2, 1).applyMatrix3(coords.matrix).toArray()).toEqual([4.25, 2.8]);
  expect(wrapMode(map.wrapS)).toBe(2);
  expect(wrapMode(map.wrapT)).toBe(1);
  geometry.setAttribute("color", new T.Float32BufferAttribute([1, 0.5, 0.25], 3));
  expect(vertexTint(o, m)!(0, new T.Color(0.3, 0.3, 0.3)).toArray()).toEqual([0.3, 0.15, 0.075]);
  map.dispose();
  m.dispose();
  geometry.dispose();
});

it("keeps cutouts in the shadow pass and multiplies vertex alpha by material opacity", async () => {
  const { Surfaces } = await import("../render/scene");
  const scene = new Surfaces();
  const geometry = new T.PlaneGeometry();
  geometry.setAttribute("color", new T.Float32BufferAttribute([1, 1, 1, 0, 1, 1, 1, 0.5, 1, 1, 1, 1, 1, 1, 1, 1], 4));
  const material = new T.MeshStandardMaterial({ alphaTest: 0.25, opacity: 0.5, vertexColors: true });
  const mesh = new T.Mesh(geometry, material);
  mesh.userData.tomoAsset = "screen";
  const build = () => scene.build({ meshes: [], hidden: [], furniture: [mesh] });
  const cutout = build();
  expect(cutout.solid).toBe(6);
  expect(cutout.data[9]).toBe(1);
  expect([...cutout.tiles.slice(9, 13)]).toEqual([0.25, 0, 0.5, 0.25]);
  material.alphaTest = 0;
  expect(build().solid).toBe(0);
  scene.dispose();
  geometry.dispose();
  material.dispose();
});
