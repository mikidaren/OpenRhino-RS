import init, { project_step_asset_v1 } from "tomo-body-wasm";
import { GLTFExporter } from "three/examples/jsm/exporters/GLTFExporter.js";
import * as T from "three";

type Part = {
  name: string;
  positions: number[][];
  normals: number[][];
  indices: number[];
  color: number[] | null;
};
type Projection = {
  meshes: Part[];
  nodes: { name: string; parts: number[]; children: [number, number[]][] }[];
  roots: number[];
};

// Preserve the kernel's component graph. Geometry stays shared when several
// occurrences refer to the same prototype, including in the serialized GLB.
async function toGlb(asset: Projection) {
  const prototypes = asset.meshes.map((part) => {
    const g = new T.BufferGeometry();
    g.setAttribute("position", new T.Float32BufferAttribute(part.positions.flat(), 3));
    g.setAttribute("normal", new T.Float32BufferAttribute(part.normals.flat(), 3));
    g.setIndex(part.indices);
    const m = new T.MeshStandardMaterial({
      color: part.color ? new T.Color().fromArray(part.color) : 0xbac3ca,
      roughness: 0.58,
      side: T.DoubleSide,
    });
    const mesh = new T.Mesh(g, m);
    mesh.name = part.name;
    return mesh;
  });
  let count = 0;
  function occurrence(index: number) {
    const node = asset.nodes[index],
      group = new T.Group();
    group.name = node.name;
    for (const part of node.parts) {
      group.add(prototypes[part].clone());
      count++;
    }
    for (const [id, m] of node.children) {
      const child = occurrence(id);
      child.applyMatrix4(new T.Matrix4().fromArray(m));
      group.add(child);
    }
    return group;
  }
  const root = new T.Group();
  for (const index of asset.roots) root.add(occurrence(index));
  root.rotation.x = -Math.PI / 2;
  root.userData = { sourceFormat: "STEP", parts: count };
  const bytes = await new GLTFExporter().parseAsync(root, { binary: true });
  if (!(bytes instanceof ArrayBuffer)) throw Error("GLB 转换失败");
  return bytes;
}
self.onmessage = async ({ data: file }: MessageEvent<File>) => {
  try {
    const [text] = await Promise.all([file.text(), init()]);
    const result = JSON.parse(project_step_asset_v1(text));
    if (result.error) throw Error(result.error);
    const bytes = await toGlb(result);
    self.postMessage({ bytes }, { transfer: [bytes] });
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message : String(error) });
  }
};
