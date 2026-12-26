import * as T from "three";
import { display, pose, type Model } from "./model";
import type { Instance } from "./archive";

// Each draw keeps an occurrence-to-project lookup. Only unselected, opaque
// instances can share a draw without changing drag previews or alpha sorting.
export function batch(model: Model, items: Instance[], unit: number) {
  const sample = display(model, items[0], unit);
  const members: T.Mesh[] = [];
  sample.traverseVisible((o) => {
    if (o instanceof T.Mesh) members.push(o);
  });
  if (
    items.length < 2 ||
    members.some((m) => m.matrixWorld.determinant() < 0 || [m.material].flat().some((mat) => mat.transparent))
  ) {
    return items.map((i, k) => ({ object: k ? display(model, i, unit) : sample, owners: [i] }));
  }
  const pivot = new T.Object3D();
  const offset = new T.Matrix4();
  const transforms = items.map((i) => {
    const p = pose(pivot, i, unit);
    p.updateMatrix();
    return p.matrix.clone().multiply(offset.makeTranslation(-i.mount.base[0], -i.mount.base[1], -i.mount.base[2]));
  });
  const origin = transforms[0].clone().invert();
  const groups = new Map<string, T.Mesh[]>();
  for (const m of members) {
    const key = [m.geometry.uuid, ...[m.material].flat().map((x) => x.uuid)].join("/");
    const list = groups.get(key) ?? [];
    list.push(m);
    groups.set(key, list);
  }
  return [...groups.values()].map((parts) => {
    const first = parts[0];
    const object = new T.InstancedMesh(first.geometry, first.material, parts.length * items.length);
    const owners: Instance[] = [];
    const world = new T.Matrix4();
    for (const part of parts) {
      const local = new T.Matrix4().multiplyMatrices(origin, part.matrixWorld);
      for (let i = 0; i < items.length; i++) {
        object.setMatrixAt(owners.length, world.multiplyMatrices(transforms[i], local));
        owners.push(items[i]);
      }
    }
    object.computeBoundingBox();
    return { object, owners };
  });
}
