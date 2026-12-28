import { Quaternion, Vector3 } from "three";
import type { Instance } from "./archive";

// Preserve the spacing and orientation of the set relative to the active base point.
export function relocate(anchor: Instance, target: Pick<Instance, "point" | "plane">) {
  const delta = new Quaternion(...target.plane).multiply(new Quaternion(...anchor.plane).invert());
  const from = new Vector3(...anchor.point);
  const to = new Vector3(...target.point);
  return (item: Instance): Instance => ({
    ...item,
    point: new Vector3(...item.point).sub(from).applyQuaternion(delta).add(to).toArray(),
    plane: delta
      .clone()
      .multiply(new Quaternion(...item.plane))
      .toArray(),
  });
}

export function rotateSet(items: Instance[], keys: ReadonlySet<string>, degrees: number) {
  const center = new Vector3();
  for (const item of items) if (keys.has(item.key)) center.add(new Vector3(...item.point));
  center.divideScalar(keys.size);
  const spin = new Quaternion().setFromAxisAngle(new Vector3(0, 0, 1), (degrees * Math.PI) / 180);
  return items.map((item) =>
    keys.has(item.key)
      ? {
          ...item,
          point: new Vector3(...item.point).sub(center).applyQuaternion(spin).add(center).toArray(),
          plane: spin
            .clone()
            .multiply(new Quaternion(...item.plane))
            .toArray(),
        }
      : item,
  );
}
