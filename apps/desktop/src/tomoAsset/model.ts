import { indexZones, applyFinishes, type Zone } from "./finishes";
import { authoredTreeRoot } from "./builtinTrees";
import * as T from "three";
import type { Instance, Mount, Point } from "./archive";
export type Model = {
  root: T.Group;
  proxy: T.Group;
  dimensions: Point;
  thumb: string;
  zones?: Zone[];
  triangles?: number;
  stepParts?: number;
};
export { digest } from "./digest";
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
  const mid = (box.max.z - box.min.z) * 0.5;
  cam.position.set(1.8 * r, -2.8 * r, mid + 1.42 * r);
  cam.lookAt(0, 0, mid);
  renderer.render(scene, cam);
  scene.remove(root);
  return renderer.domElement.toDataURL("image/png");
}
export async function decode(bytes: ArrayBuffer): Promise<Model> {
  if (!(bytes instanceof ArrayBuffer)) throw Error("Expected ArrayBuffer");
  if (bytes.byteLength < 12) throw Error("GLB 2.0 required");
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
  const zones = indexZones(meshes);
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
      m.userData.zone = mesh.userData.zone;
      proxy.add(m);
    }
  }
  return {
    root,
    proxy: proxy.children.length ? proxy : root,
    dimensions: box.getSize(new T.Vector3()).toArray(),
    zones,
    thumb: preview(root, box),
    triangles: meshes.reduce(
      (sum, { geometry }) => sum + (geometry.index ?? geometry.attributes.position).count / 3,
      0,
    ),
    stepParts: scene.children[0]?.userData.sourceFormat === "STEP" ? meshes.length : undefined,
  };
}
export const defaultMount = (id?: string): Mount => ({ turn: 0, base: authoredTreeRoot(id), size: 1 });
export function display(model: Model, i: Instance, unit: number, full = false) {
  const obj = new T.Group(),
    shape = (full ? model.root : model.proxy).clone();
  pose(obj, i, unit);
  const base = Array.isArray(i?.mount?.base) && i.mount.base.length === 3 && i.mount.base.every(Number.isFinite) ? i.mount.base : [0, 0, 0];
  shape.position.fromArray(base).negate();
  applyFinishes(shape, i, unit);
  obj.add(shape);
  obj.updateMatrixWorld(true);
  return obj;
}

export function pose<TObj extends T.Object3D>(obj: TObj, i: Instance, unit: number) {
  const point = Array.isArray(i?.point) && i.point.length === 3 && i.point.every(Number.isFinite) ? i.point : [0, 0, 0];
  obj.position.fromArray(point);
  const plane = Array.isArray(i?.plane) && i.plane.length === 4 && i.plane.every(Number.isFinite) ? i.plane : [0, 0, 0, 1];
  obj.quaternion.fromArray(plane);
  const angle = Number.isFinite(i?.angle) ? i.angle : 0;
  const turn = Number.isFinite(i?.mount?.turn) ? i.mount.turn : 0;
  obj.rotateZ(((angle + turn) * Math.PI) / 180);
  const scale = Number.isFinite(i?.scale) && Number.isFinite(i?.mount?.size) && Number.isFinite(unit) && unit !== 0
    ? (i.scale * i.mount.size) / unit
    : 1;
  obj.scale.setScalar(scale);
  if (i?.stretch && Array.isArray(i.stretch) && i.stretch.length === 3 && i.stretch.every(Number.isFinite)) obj.scale.multiply(new T.Vector3(...i.stretch));
  return obj;
}
