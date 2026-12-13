import { afterEach, expect, it, vi } from "vitest";
import { Mesh, MeshBasicMaterial, PlaneGeometry, Scene, Texture, TextureLoader } from "three";
import type { ReferenceImage } from "../core/referenceImage";
import { createReferencePlanes } from "./referencePlanes";

afterEach(() => { vi.restoreAllMocks(); });

function setup() {
  const pending: Array<() => void> = [];
  const load = vi.spyOn(TextureLoader.prototype, "load").mockImplementation((_url, ready) => {
    const texture = new Texture();
    pending.push(() => { texture.image = {}; ready?.(texture); });
    return texture;
  });
  const scene = new Scene();
  const invalidate = vi.fn();
  const planes = createReferencePlanes(scene, invalidate);
  const meshes = scene.children[0].children as Mesh<PlaneGeometry, MeshBasicMaterial>[];
  const image: ReferenceImage = {
    id: "A", name: "plan", plane: "top", opacity: 0.8, visible: true,
    origin: {x:0,y:0,z:0}, width:4, height:2, pixelWidth:128, pixelHeight:64,
    dataUrl:"data:image/png;base64,YQ==", mimeType:"image/png",
  };
  return { pending, load, invalidate, planes, meshes, image, scene };
}

it("shares pending and loaded sheets but not material, visibility, or placement", () => {
  const { pending, load, invalidate, planes, meshes, image, scene } = setup();
  const other: ReferenceImage = { ...image, id:"B", plane:"front", opacity:0.25, flipHorizontal:true };
  planes.update([image,other]);
  const [a,b] = meshes;
  expect(a.material.map).toBe(b.material.map);
  expect(a.material).not.toBe(b.material);
  expect(b.material.opacity).toBe(0.25);
  expect(b.scale.x).toBe(-4);
  expect(a.visible || b.visible).toBe(false);
  const dispose = vi.spyOn(a.material.map!, "dispose");
  pending[0]();
  expect(invalidate).toHaveBeenCalledOnce();
  expect(a.visible && b.visible).toBe(true);
  planes.update([{...image, visible:false},other]);
  expect(a.visible).toBe(false);
  expect(b.visible).toBe(true);
  planes.update([other,{ ...image, id:"C" }]);
  expect(meshes[1].visible).toBe(true);
  expect(load).toHaveBeenCalledOnce();
  expect(dispose).not.toHaveBeenCalled();
  planes.dispose();
  expect(dispose).toHaveBeenCalledOnce();
  expect(scene.children).toHaveLength(0);
});

it("ignores late image callbacks after source replacement, removal and teardown", () => {
  const { pending, planes, invalidate, image, meshes } = setup();
  planes.update([image]);
  const removed = meshes[0].material.map!;
  const old = vi.spyOn(removed, "dispose");
  planes.update([{ ...image, dataUrl:"data:image/png;base64,Yg==" }]);
  expect(old).toHaveBeenCalledOnce();
  planes.update([]);
  planes.update([image]);
  pending[0]();
  expect(removed.image).toBeNull();
  expect(meshes[0].visible).toBe(false);
  planes.dispose();
  pending[1]();
  pending[2]();
  expect(invalidate).not.toHaveBeenCalled();
});
