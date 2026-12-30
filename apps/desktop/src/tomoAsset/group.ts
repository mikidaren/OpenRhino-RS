import { Quaternion, Vector3 } from "three";
import type { Instance } from "./archive";

function finitePoint(value: unknown): Vector3 | undefined {
  if (Array.isArray(value) && value.length === 3 && value.every(Number.isFinite)) {
    return new Vector3(value[0], value[1], value[2]);
  }
  return undefined;
}

function finiteQuat(value: unknown): Quaternion | undefined {
  if (Array.isArray(value) && value.length === 4 && value.every(Number.isFinite)) {
    const q = new Quaternion(value[0], value[1], value[2], value[3]);
    if (q.length() > 0 && [q.x, q.y, q.z, q.w].every(Number.isFinite)) return q;
  }
  return undefined;
}

// Preserve the spacing and orientation of the set relative to the active base point.
export function relocate(anchor: Instance, target: Pick<Instance, "point" | "plane">) {
  if (!anchor || !target) return (item: Instance) => item;
  const targetPlane = finiteQuat(target.plane);
  const anchorPlane = finiteQuat(anchor.plane);
  const from = finitePoint(anchor.point);
  const to = finitePoint(target.point);
  if (!targetPlane || !anchorPlane || !from || !to) return (item: Instance) => item;
  const delta = targetPlane.clone().multiply(anchorPlane.clone().invert());
  if (![delta.x, delta.y, delta.z, delta.w].every(Number.isFinite)) return (item: Instance) => item;
  return (item: Instance): Instance => {
    if (!item) return item;
    const itemPoint = finitePoint(item.point);
    const itemPlane = finiteQuat(item.plane);
    if (!itemPoint || !itemPlane) return item;
    const point = itemPoint.sub(from).applyQuaternion(delta).add(to);
    const plane = delta.clone().multiply(itemPlane);
    if (![point.x, point.y, point.z].every(Number.isFinite)) return item;
    if (![plane.x, plane.y, plane.z, plane.w].every(Number.isFinite)) return item;
    return {
      ...item,
      point: point.toArray() as Instance["point"],
      plane: plane.toArray() as Instance["plane"],
    };
  };
}

export function rotateSet(items: Instance[], keys: ReadonlySet<string>, degrees: number): Instance[] {
  if (!Array.isArray(items)) return [];
  const selected = keys && typeof (keys as { has?: unknown }).has === "function" ? keys : new Set<string>();
  if (!Number.isFinite(degrees)) return items.map((item) => item);
  if (selected.size === 0) return items.map((item) => item);
  const center = new Vector3();
  let count = 0;
  for (const item of items) {
    if (selected.has(item?.key)) {
      const p = finitePoint(item?.point);
      if (p) {
        center.add(p);
        count++;
      }
    }
  }
  if (count > 0) center.divideScalar(count);
  else center.set(0, 0, 0);
  const spin = new Quaternion().setFromAxisAngle(new Vector3(0, 0, 1), (degrees * Math.PI) / 180);
  if (![spin.x, spin.y, spin.z, spin.w].every(Number.isFinite) || spin.length() === 0) return items.map((item) => item);
  return items.map((item) => {
    if (!item || !selected.has(item.key)) return item;
    const itemPoint = finitePoint(item.point);
    const itemPlane = finiteQuat(item.plane);
    if (!itemPoint || !itemPlane) return item;
    const p = itemPoint.sub(center).applyQuaternion(spin).add(center);
    const plane = spin.clone().multiply(itemPlane);
    if (![p.x, p.y, p.z].every(Number.isFinite)) return item;
    if (![plane.x, plane.y, plane.z, plane.w].every(Number.isFinite)) return item;
    return {
      ...item,
      point: p.toArray() as Instance["point"],
      plane: plane.toArray() as Instance["plane"],
    };
  });
}