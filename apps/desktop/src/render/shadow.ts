import { Box3, Camera, Frustum, Matrix4, OrthographicCamera, Vector3 } from "three";
const axes = ["x", "y", "z"] as const;

function isFiniteBox(box: Box3) {
  return Number.isFinite(box.min.x) && Number.isFinite(box.min.y) && Number.isFinite(box.min.z) &&
    Number.isFinite(box.max.x) && Number.isFinite(box.max.y) && Number.isFinite(box.max.z);
}

// Tighten the receiver bounds against the six camera planes. For each axis,
// the most positive corner gives the distance we can move toward the plane.
// This also handles continuous site slabs with no corner inside the camera.
function clip(box: Box3, frustum: Frustum, corner: Vector3) {
  for (const plane of frustum.planes) {
    const n = plane.normal;
    if (!Number.isFinite(plane.constant)) return false;
    for (const k of axes) corner[k] = n[k] > 0 ? box.max[k] : box.min[k];
    const d = plane.distanceToPoint(corner);
    if (!Number.isFinite(d)) return false;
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
function span(lo: number, hi: number, minimum: number, resolution: number) {
  const minSpan = Number.isFinite(minimum) && minimum > 0 ? minimum : 1e-6;
  const range = Math.max((Number.isFinite(hi) && Number.isFinite(lo)) ? hi - lo : minSpan, minSpan);
  if (!Number.isFinite(range) || range <= 0) return [lo, hi];
  const size = 2 ** (Math.ceil(16 * Math.log2(range * 1.04)) / 16);
  if (!Number.isFinite(size) || size <= 0) return [lo, hi];
  const texel = size / resolution;
  if (!Number.isFinite(texel) || texel === 0) return [lo, hi];
  const center = Math.round(((lo + hi) * 0.5) / texel) * texel;
  return [center - size / 2, center + size / 2];
}

export function fitShadow(light: OrthographicCamera, camera: Camera, bounds: readonly Box3[], radius: number, resolution = 2048) {
  if (!light || !camera || !Array.isArray(bounds)) return;
  if (!Number.isFinite(radius) || radius <= 0 || !Number.isFinite(resolution) || resolution <= 0) return;
  const mwInv = light.matrixWorldInverse;
  if (!mwInv || !Array.isArray(mwInv.elements) || mwInv.elements.some((v) => !Number.isFinite(v))) return;
  if (Math.abs(mwInv.determinant()) < 1e-12) return;
  let fm: Matrix4;
  try {
    fm = new Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
  } catch {
    return;
  }
  if (!fm || fm.elements.some((v) => !Number.isFinite(v))) return;
  const frustum = new Frustum().setFromProjectionMatrix(fm);
  const receivers = new Box3(),
    box = new Box3(),
    corner = new Vector3();
  for (const source of bounds) {
    if (!source || !isFiniteBox(source) || source.isEmpty()) continue;
    box.copy(source);
    if (clip(box, frustum, corner)) {
      const transformed = box.applyMatrix4(light.matrixWorldInverse);
      if (isFiniteBox(transformed)) receivers.union(transformed);
    }
  }
  if (receivers.isEmpty()) return;
  const { min, max } = receivers;
  const floor = radius / 65536;
  [light.left, light.right] = span(min.x, max.x, floor, resolution);
  [light.bottom, light.top] = span(min.y, max.y, floor, resolution);
  // A building outside the camera can still cast onto a visible courtyard.
  // Keep its near depth if its footprint overlaps the cropped light map.
  let front = max.z;
  for (const source of bounds) {
    if (!source || !isFiniteBox(source) || source.isEmpty()) continue;
    box.copy(source).applyMatrix4(light.matrixWorldInverse);
    if (!isFiniteBox(box)) continue;
    if (box.min.x > light.right || box.max.x < light.left || box.min.y > light.top || box.max.y < light.bottom)
      continue;
    front = Math.max(front, box.max.z);
  }
  const pad = Math.max(light.right - light.left, light.top - light.bottom) * 0.02;
  if (!Number.isFinite(pad) || pad <= 0) {
    light.updateProjectionMatrix();
    return;
  }
  light.near = Math.floor(-front / pad - 1) * pad;
  light.far = Math.ceil(-min.z / pad + 1) * pad;
  if (!Number.isFinite(light.near)) light.near = 0;
  if (!Number.isFinite(light.far)) light.far = 0;
  light.updateProjectionMatrix();
}
/** Actual pixel demand, not document component count. The renderer enforces
 * its active device limit and a single-depth-texture memory budget. */
export function shadowResolution(width: number, height: number, moving: boolean) {
  const pixels = Math.max(width, height);
  if (!Number.isFinite(pixels) || pixels <= 0 || moving) return 2048;
  return pixels > 1024 ? 4096 : 2048;
}
