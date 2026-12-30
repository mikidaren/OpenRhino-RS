import * as T from "three";
import { GLTFExporter } from "three/examples/jsm/exporters/GLTFExporter.js";
import type { TriMeshData } from "../types/blueprint";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { createExactInteractionSelectionV2 } from "../app/exactInteractionSelectionV2";
import { KernelReadDisplay } from "../viewport/kernelReadDisplay";

type Picks = ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
export function captureSelection(
  name: string,
  unit: number,
  meshes: readonly TriMeshData[],
  picks: Picks,
  view?: KernelReadProjectionV2,
) {
  const scale = Number.isFinite(unit) && unit > 0 ? unit : 1;
  const ids = new Set<string>();
  if (picks.view && picks.view === view) {
    if (picks.body?.intent === "body") ids.add(picks.body.pick.bodyId);
    for (const pick of picks.group?.bodies ?? []) ids.add(pick.bodyId);
  }
  if (!ids.size && !meshes.length) throw Error("请先选中完整实体或网格，再打开资产库");
  const display = new KernelReadDisplay();
  const group = new T.Group();
  const ownedMaterials = new Set<T.Material>();
  try {
    if (ids.size) {
      display.setMode("rendered");
      display.sync(undefined, view);
      display.group.updateMatrixWorld(true);
      for (const id of ids) {
        const source = display.renderSurface(id);
        if (!source || !source.geometry) throw Error("所选实体没有可用的显示网格");
        const copy = new T.Mesh(source.geometry.clone(), source.material);
        copy.applyMatrix4(source.matrixWorld);
        copy.name = id;
        group.add(copy);
      }
    }
    for (const mesh of meshes) {
      const g = new T.BufferGeometry();
      g.setAttribute(
        "position",
        new T.Float32BufferAttribute(
          mesh.positions.flat().map((v) => v * scale),
          3,
        ),
      );
      g.setIndex(mesh.indices);
      if (mesh.normals.length === mesh.positions.length)
        g.setAttribute("normal", new T.Float32BufferAttribute(mesh.normals.flat(), 3));
      else g.computeVertexNormals();
      const rgb = Array.isArray(mesh.color) && mesh.color.length >= 3 ? mesh.color : [204, 204, 204];
      const material = new T.MeshStandardMaterial({
        color: new T.Color()
          .fromArray(rgb)
          .multiplyScalar(1 / 255)
          .convertSRGBToLinear(),
        roughness: mesh.roughness ?? 0.6,
        metalness: mesh.metalness ?? 0,
        opacity: mesh.opacity ?? 1,
        transparent: (mesh.opacity ?? 1) < 1,
        side: T.DoubleSide,
      });
      ownedMaterials.add(material);
      const obj = new T.Mesh(g, material);
      obj.name = mesh.name || mesh.id;
      group.add(obj);
    }
  } catch (error) {
    group.traverse((obj) => {
      if (obj instanceof T.Mesh) obj.geometry?.dispose();
    });
    for (const mat of ownedMaterials) mat.dispose();
    display.dispose();
    throw error;
  }
  return serialize(group, name).finally(() => {
    group.traverse((obj) => {
      if (obj instanceof T.Mesh) obj.geometry?.dispose();
    });
    for (const mat of ownedMaterials) mat.dispose();
    display.dispose();
  });
}
async function serialize(group: T.Group, name: string) {
  const box = new T.Box3().setFromObject(group);
  if (!box.isEmpty() && Number.isFinite(box.min.z)) {
    const center = box.getCenter(new T.Vector3());
    const offset = new T.Vector3(center.x, center.y, box.min.z);
    if (Number.isFinite(offset.x) && Number.isFinite(offset.y) && Number.isFinite(offset.z)) {
      // Rebase the group before serialization so survey coordinates stay out of the definition.
      for (const child of group.children) child.position.sub(offset);
    }
  }
  group.rotation.x = -Math.PI / 2;
  group.name = name;
  const bytes = await new GLTFExporter().parseAsync(group, { binary: true });
  if (!(bytes instanceof ArrayBuffer)) throw Error("无法生成资产");
  return new File([bytes], name + ".glb", { type: "model/gltf-binary" });
}
