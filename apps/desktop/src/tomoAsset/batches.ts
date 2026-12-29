import * as T from "three";
import { display, pose, type Model } from "./model";
import type { Instance } from "./archive";

// Each draw keeps an occurrence-to-project lookup. Only unselected, opaque
// instances can share a draw without changing drag previews or alpha sorting.
export function batch(
  model: Model,
  items: Instance[],
  unit: number,
  full = false,
): { object: T.Object3D; owners: Instance[] }[] {
  const sample = display(model, items[0], unit, full);
  const members: T.Mesh[] = [];
  sample.traverseVisible((o) => {
    if (o instanceof T.Mesh) members.push(o);
  });
  if (
    items.length < 2 ||
    members.some((m) => m.matrixWorld.determinant() < 0 || [m.material].flat().some((mat) => mat.transparent))
  ) {
    return items.map((i, k) => ({ object: k ? display(model, i, unit, full) : sample, owners: [i] }));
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

// Keep culling and picking local in large plans. One edit only invalidates
// the two affected cells, even if the family spans several buildings.
export class CellBatches {
  private current = new Map<
    string,
    { members: Instance[]; draws: ReturnType<typeof batch>; model: Model; unit: number }
  >();
  update(items: Instance[], models: Map<string, Model>, unit: number, full = false) {
    const buckets = new Map<string, Instance[]>();
    for (const i of items) {
      const cell = i.point.map((v) => Math.floor((v * unit) / 16));
      const key = JSON.stringify([cell, i.id, i.finish, i.color, i.zones, full && models.get(i.id)!.root !== models.get(i.id)!.proxy]);
      const list = buckets.get(key) ?? [];
      list.push(i);
      buckets.set(key, list);
    }
    const next: typeof this.current = new Map();
    for (const [key, members] of buckets) {
      const old = this.current.get(key);
      const model = models.get(members[0].id)!;
      if (
        old &&
        old.model === model &&
        old.unit === unit &&
        old.members.length === members.length &&
        members.every((m, j) => m === old.members[j])
      ) {
        next.set(key, old);
        this.current.delete(key);
      } else next.set(key, { members, model, unit, draws: batch(model, members, unit, full) });
    }
    this.dispose();
    this.current = next;
    return Array.from(next.values()).flatMap((b) => b.draws);
  }
  dispose() {
    const materials = new Set<T.Material>();
    for (const cell of this.current.values())
      for (const { object } of cell.draws) {
        if (object instanceof T.InstancedMesh) object.dispose();
        object.traverse((child) => {
          if (
            child instanceof T.Mesh &&
            child.material instanceof T.Material &&
            child.material.userData.tomoAssetOverride
          )
            materials.add(child.material);
        });
      }
    for (const m of materials) m.dispose();
    this.current.clear();
  }
}
