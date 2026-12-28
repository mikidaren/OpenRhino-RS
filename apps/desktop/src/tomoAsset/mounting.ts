import { Matrix4, Plane, Quaternion, Ray, Vector3 } from "three";
import type { CPlaneState } from "../viewport/cplane";
import type { Instance } from "./archive";

export type Mounting = "workplane" | "upright" | "surface";
type Placement = Pick<Instance, "point" | "plane">;
type Face = { point?: Vector3; normal?: Vector3 };
const up = new Vector3(0, 0, 1);

export function placement(
  mode: Mounting,
  ray: Ray,
  workplane: CPlaneState,
  surface: () => Face | undefined,
): Placement | undefined {
  if (mode === "workplane") {
    const x = new Vector3(...workplane.xAxis);
    const y = new Vector3(...workplane.yAxis);
    const z = new Vector3().crossVectors(x, y).normalize();
    const plane = new Plane().setFromNormalAndCoplanarPoint(z, new Vector3(...workplane.origin));
    const point = ray.intersectPlane(plane, new Vector3());
    if (!point) return;
    const pose = new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(x, y, z));
    return { point: point.toArray(), plane: pose.toArray() };
  }
  const hit = surface();
  if (!hit?.point || !hit.normal) return;
  const pose = new Quaternion();
  if (mode === "surface") {
    const normal = hit.normal.clone();
    if (normal.dot(ray.direction) > 0) normal.negate();
    // Swing the base onto the face without adding a turn around its normal.
    pose.setFromUnitVectors(up, normal);
  }
  return { point: hit.point.toArray(), plane: pose.toArray() };
}
