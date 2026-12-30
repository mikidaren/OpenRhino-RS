import { Matrix4, Plane, Quaternion, Ray, Vector3 } from "three";
import type { CPlaneState } from "../viewport/cplane";
import type { Instance } from "./archive";

export type Mounting = "workplane" | "upright" | "surface";
type Placement = Pick<Instance, "point" | "plane">;
type Face = { point?: Vector3 | number[] | { x: number; y: number; z: number }; normal?: Vector3 | number[] | { x: number; y: number; z: number } };
const up = new Vector3(0, 0, 1);

function toVector(value: unknown): Vector3 | undefined {
  if (value instanceof Vector3) {
    if (![value.x, value.y, value.z].every(Number.isFinite)) return;
    return value.clone();
  }
  if (Array.isArray(value) && value.length === 3 && value.every(Number.isFinite)) {
    return new Vector3(value[0], value[1], value[2]);
  }
  if (value && typeof value === "object" && "x" in (value as any) && "y" in (value as any) && "z" in (value as any)) {
    const v = value as { x: number; y: number; z: number };
    if ([v.x, v.y, v.z].every(Number.isFinite)) return new Vector3(v.x, v.y, v.z);
  }
  return;
}

function finiteQuatArray(value: unknown): [number, number, number, number] | undefined {
  if (Array.isArray(value) && value.length === 4 && value.every(Number.isFinite)) {
    const q = new Quaternion(value[0], value[1], value[2], value[3]);
    if (q.length() > 0 && [q.x, q.y, q.z, q.w].every(Number.isFinite)) {
      return [q.x, q.y, q.z, q.w];
    }
  }
  return;
}

export function placement(
  mode: Mounting,
  ray: Ray,
  workplane: CPlaneState,
  surface: () => Face | undefined,
): Placement | undefined {
  if (mode === "workplane") {
    const x = toVector(workplane?.xAxis);
    const y = toVector(workplane?.yAxis);
    if (!x || !y || x.length() === 0 || y.length() === 0) return;
    const z = new Vector3().crossVectors(x, y);
    if (z.length() === 0 || ![z.x, z.y, z.z].every(Number.isFinite)) return;
    const origin = toVector(workplane?.origin) ?? new Vector3();
    const plane = new Plane().setFromNormalAndCoplanarPoint(z.clone().normalize(), origin);
    if (!ray || typeof ray.intersectPlane !== "function") return;
    const point = ray.intersectPlane(plane, new Vector3());
    if (!point || ![point.x, point.y, point.z].every(Number.isFinite)) return;
    let pose: Quaternion;
    try {
      // makeBasis expects orthonormal-ish basis; fall back safely if invalid.
      const basis = new Matrix4().makeBasis(x.clone().normalize(), y.clone().normalize(), z.clone().normalize());
      pose = new Quaternion().setFromRotationMatrix(basis);
    } catch {
      return;
    }
    const planeArr = finiteQuatArray(pose.toArray() as unknown);
    if (!planeArr) return;
    return { point: point.toArray() as Instance["point"], plane: planeArr };
  }
  if (mode !== "surface" && mode !== "upright") return;
  const hit = typeof surface === "function" ? surface() : undefined;
  if (!hit) return;
  const pointVec = toVector(hit.point);
  const normalVec = toVector(hit.normal);
  if (!pointVec || !normalVec || normalVec.length() === 0) return;
  normalVec.normalize();
  const rayDir = toVector(ray?.direction);
  if (rayDir && rayDir.length() > 0 && normalVec.dot(rayDir) > 0) normalVec.negate();
  const pose = new Quaternion();
  if (mode === "surface") {
    pose.setFromUnitVectors(up, normalVec);
    const planeArr = finiteQuatArray(pose.toArray() as unknown);
    if (!planeArr) return;
    return { point: pointVec.toArray() as Instance["point"], plane: planeArr };
  }
  // upright
  const planeArr = finiteQuatArray(pose.toArray() as unknown) ?? [0, 0, 0, 1];
  return { point: pointVec.toArray() as Instance["point"], plane: planeArr };
}