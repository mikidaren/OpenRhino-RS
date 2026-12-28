import { Box3, Camera, Frustum, Matrix4, OrthographicCamera, Vector3 } from "three";
const axes = ["x", "y", "z"] as const;

// Tighten the receiver bounds against the six camera planes. For each axis,
// the most positive corner gives the distance we can move toward the plane.
// This also handles continuous site slabs with no corner inside the camera.
function clip(box: Box3, frustum: Frustum, corner: Vector3) {
  for (const plane of frustum.planes) {
    const n = plane.normal;
    for (const k of axes) corner[k] = n[k] > 0 ? box.max[k] : box.min[k];
    const d = plane.distanceToPoint(corner);
    if (d < 0) return false;
    for (const k of axes) {
      if (n[k] > 0) box.min[k] = Math.max(box.min[k], corner[k] - d / n[k]);
      if (n[k] < 0) box.max[k] = Math.min(box.max[k], corner[k] - d / n[k]);
    }
  }
  return true;
}

// Snap both the scale and the centre in a fixed light basis. Small camera
// movements then reuse the same shadow map in the native renderer.
function span(lo: number, hi: number, minimum: number) {
  const size = 2 ** (Math.ceil(16 * Math.log2(Math.max(hi - lo, minimum) * 1.04)) / 16);
  const texel = size / 2048;
  const center = Math.round(((lo + hi) * 0.5) / texel) * texel;
  return [center - size / 2, center + size / 2];
}

export function fitShadow(light: OrthographicCamera, camera: Camera, bounds: readonly Box3[], radius: number) {
  const frustum = new Frustum().setFromProjectionMatrix(
    new Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse),
  );
  const receivers = new Box3(),
    box = new Box3(),
    corner = new Vector3();
  for (const source of bounds) {
    box.copy(source);
    if (clip(box, frustum, corner)) receivers.union(box.applyMatrix4(light.matrixWorldInverse));
  }
  if (receivers.isEmpty()) return;
  const { min, max } = receivers;
  const floor = radius / 65536;
  [light.left, light.right] = span(min.x, max.x, floor);
  [light.bottom, light.top] = span(min.y, max.y, floor);
  // A building outside the camera can still cast onto a visible courtyard.
  // Keep its near depth if its footprint overlaps the cropped light map.
  let front = max.z;
  for (const source of bounds) {
    box.copy(source).applyMatrix4(light.matrixWorldInverse);
    if (box.min.x > light.right || box.max.x < light.left || box.min.y > light.top || box.max.y < light.bottom)
      continue;
    front = Math.max(front, box.max.z);
  }
  const pad = Math.max(light.right - light.left, light.top - light.bottom) * 0.02;
  light.near = Math.floor(-front / pad - 1) * pad;
  light.far = Math.ceil(-min.z / pad + 1) * pad;
  light.updateProjectionMatrix();
}
