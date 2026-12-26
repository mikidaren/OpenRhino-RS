import { ARCH_MATERIALS } from "../rhino/arch";
import * as T from "three";
import type { Instance, Mount, Point } from "./archive";
export type Model = { root: T.Group; proxy: T.Group; dimensions: Point; thumb: string; stepParts?: number };
export async function digest(bytes: ArrayBuffer) {
  return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), (n) =>
    n.toString(16).padStart(2, "0"),
  ).join("");
}
let renderer: T.WebGLRenderer | undefined;
function preview(root: T.Group, box: T.Box3) {
  renderer ??= new T.WebGLRenderer({ alpha: true, antialias: true });
  renderer.setSize(320, 260);
  const scene = new T.Scene(),
    light = new T.DirectionalLight(0xfff4de, 2.4);
  light.position.set(-2, -4, 6);
  scene.add(new T.HemisphereLight(0xffffff, 0xe0dacf, 2), light, root);
  const r = box.getSize(new T.Vector3()).length() * 0.53;
  const cam = new T.OrthographicCamera(-1.23 * r, 1.23 * r, r, -r, 0.01 * r, 8 * r);
  cam.up.set(0, 0, 1);
  cam.position.set(1.8 * r, -2.8 * r, 1.9 * r);
  cam.lookAt(0, 0, r * 0.48);
  renderer.render(scene, cam);
  scene.remove(root);
  return renderer.domElement.toDataURL("image/png");
}
export async function decode(bytes: ArrayBuffer): Promise<Model> {
  const view = new DataView(bytes);
  if (
    view.getUint32(0, true) !== 0x46546c67 ||
    view.getUint32(4, true) !== 2 ||
    view.getUint32(8, true) !== bytes.byteLength
  )
    throw Error("GLB 2.0 required");
  const json = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 20, view.getUint32(12, true))));
  for (const r of [...(json.buffers ?? []), ...(json.images ?? [])])
    if (r.uri && !/^data:/i.test(r.uri)) throw Error("请将贴图和几何嵌入 GLB");
  const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
  const loader = new GLTFLoader(
    new T.LoadingManager().setURLModifier((url) => {
      if (!/^(data|blob):/.test(url)) throw Error("External resource");
      return url;
    }),
  );
  const { scene } = await loader.parseAsync(bytes, "");
  const chart = new T.Group(),
    root = new T.Group();
  chart.rotation.x = Math.PI / 2;
  chart.add(scene);
  root.add(chart);
  const box = new T.Box3().setFromObject(root),
    center = box.getCenter(new T.Vector3());
  if (box.isEmpty()) throw Error("Empty GLB");
  chart.position.set(-center.x, -center.y, -box.min.z);
  root.updateMatrixWorld(true);
  let vertices = 0;
  const meshes: T.Mesh[] = [];
  scene.traverse((o) => {
    if ((o as T.Mesh).isMesh) {
      const mesh = o as T.Mesh;
      if ((mesh as T.SkinnedMesh).isSkinnedMesh || (mesh as T.InstancedMesh).isInstancedMesh)
        throw Error("Static GLB required");
      meshes.push(mesh);
      vertices += mesh.geometry.attributes.position.count;
      if (!mesh.geometry.attributes.normal) mesh.geometry.computeVertexNormals();
    }
  });
  if (!vertices) throw Error("No triangle mesh");
  const proxy = new T.Group();
  if (vertices > 90000) {
    const unit = new T.BoxGeometry();
    for (const mesh of meshes) {
      const b = new T.Box3().setFromObject(mesh);
      const m = new T.Mesh(
        unit,
        new T.MeshStandardMaterial({
          color: mesh.material instanceof T.MeshStandardMaterial ? mesh.material.color : 0x999999,
        }),
      );
      b.getSize(m.scale);
      b.getCenter(m.position);
      proxy.add(m);
    }
  }
  return {
    root,
    proxy: proxy.children.length ? proxy : root,
    dimensions: box.getSize(new T.Vector3()).toArray(),
    thumb: preview(root, box),
    stepParts: scene.children[0]?.userData.sourceFormat === "STEP" ? meshes.length : undefined,
  };
}
export const defaultMount = (): Mount => ({ turn: 0, base: [0, 0, 0], size: 1 });
export function display(model: Model, i: Instance, unit: number, full = false) {
  const obj = new T.Group(),
    shape = (full ? model.root : model.proxy).clone();
  pose(obj, i, unit);
  shape.position.fromArray(i.mount.base).negate();
  const finish = ARCH_MATERIALS.find((f) => f.id === i.finish);
  if (finish || i.color) {
    const override = new T.MeshStandardMaterial({
      color: finish?.color ?? i.color,
      roughness: finish?.roughness ?? 0.55,
      metalness: finish?.metalness ?? 0,
      opacity: finish?.opacity ?? 1,
      transparent: !!finish?.transparent,
    });
    override.userData.tomoAssetOverride = true;
    shape.traverse((child) => {
      if (child instanceof T.Mesh) child.material = override;
    });
  }
  obj.add(shape);
  obj.updateMatrixWorld(true);
  return obj;
}

export function pose<TObj extends T.Object3D>(obj: TObj, i: Instance, unit: number) {
  obj.position.fromArray(i.point);
  obj.quaternion.fromArray(i.plane);
  obj.rotateZ(((i.angle + i.mount.turn) * Math.PI) / 180);
  obj.scale.setScalar((i.scale * i.mount.size) / unit);
  if (i.stretch) obj.scale.multiply(new T.Vector3(...i.stretch));
  return obj;
}
