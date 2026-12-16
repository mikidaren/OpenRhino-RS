import { Mesh, type Camera, type Intersection, type Plane } from "three";

/** Checks only whether this locked triangle actually hides an ordinary Rhino
 * face behind it; it never grants the locked object selection. */
export function lockedRhinoFaceOccludes(hit: Intersection, camera: Camera, display: string): boolean {
  if (display === "wireframe" || display === "ghosted" || display === "xray") return false;
  const {object, face, point} = hit;
  if (!(object instanceof Mesh) || !face || !object.layers.test(camera.layers)) return false;
  for (let node: typeof object | typeof object.parent = object; node; node = node.parent) {
    if (!node.visible) return false;
  }
  const material = Array.isArray(object.material) ? object.material[face.materialIndex] : object.material;
  if (!material || !material.visible || !material.colorWrite || ("wireframe" in material && material.wireframe) ||
      (material.transparent && material.opacity < 1)) return false;

  const {x,y,z} = point.clone().project(camera);
  const limit = 1 + 64 * Number.EPSILON;
  if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z) ||
      Math.abs(x) > limit || Math.abs(y) > limit || Math.abs(z) > limit) return false;
  const planes = material.clippingPlanes as readonly Plane[] | null;
  if (!planes?.length) return true;
  // Three discards the union by default, or the shared intersection when requested.
  const clipped = material.clipIntersection
    ? planes.every(plane => plane.distanceToPoint(point) < 0)
    : planes.some(plane => plane.distanceToPoint(point) < 0);
  return !clipped;
}
