import * as THREE from "three";

/**
 * Rhino 6 UV texture mapping (Wave R6-6B1).
 *
 * `applyUvMapping` computes a real `uv` BufferAttribute on a BufferGeometry
 * from its position (and, for box/surface, normal) attributes, normalised
 * against the geometry bounding box so coordinates land in roughly 0..1:
 * - planar:      XY projection.
 * - box:         per-vertex dominant-normal triplanar projection (YZ/XZ/XY).
 * - cylindrical: azimuth around Z / height along Z.
 * - spherical:   azimuth around Z / polar angle from +Z.
 * - surface:     projection onto the two dominant principal axes (best-fit
 *                surface plane), a stand-in for a NURBS surface's own UVs.
 */
export type UvMappingMode = "box" | "planar" | "cylindrical" | "spherical" | "surface";

export const UV_MAPPING_MODES: UvMappingMode[] = [
  "box",
  "planar",
  "cylindrical",
  "spherical",
  "surface",
];

export function isUvMappingMode(value: string | undefined): value is UvMappingMode {
  return (
    value === "box" ||
    value === "planar" ||
    value === "cylindrical" ||
    value === "spherical" ||
    value === "surface"
  );
}

function norm01(value: number, min: number, range: number): number {
  if (!Number.isFinite(value) || !(range > 1e-12)) return 0.5;
  const t = (value - min) / range;
  return Math.min(1, Math.max(0, t));
}

/** Dominant principal axes (unit vectors, orthogonal) via power iteration. */
function principalAxes(positions: Float32Array, count: number): [THREE.Vector3, THREE.Vector3] {
  const center = new THREE.Vector3();
  for (let i = 0; i < count; i += 1) {
    center.x += positions[i * 3] ?? 0;
    center.y += positions[i * 3 + 1] ?? 0;
    center.z += positions[i * 3 + 2] ?? 0;
  }
  if (count > 0) center.divideScalar(count);
  const cov = new Float32Array(9);
  for (let i = 0; i < count; i += 1) {
    const dx = (positions[i * 3] ?? 0) - center.x;
    const dy = (positions[i * 3 + 1] ?? 0) - center.y;
    const dz = (positions[i * 3 + 2] ?? 0) - center.z;
    cov[0] = (cov[0] ?? 0) + dx * dx;
    cov[1] = (cov[1] ?? 0) + dx * dy;
    cov[2] = (cov[2] ?? 0) + dx * dz;
    cov[4] = (cov[4] ?? 0) + dy * dy;
    cov[5] = (cov[5] ?? 0) + dy * dz;
    cov[8] = (cov[8] ?? 0) + dz * dz;
  }
  cov[3] = cov[1] ?? 0;
  cov[6] = cov[2] ?? 0;
  cov[7] = cov[5] ?? 0;
  if (count > 0) for (let i = 0; i < 9; i += 1) cov[i] = (cov[i] ?? 0) / count;

  const applyCov = (v: THREE.Vector3): THREE.Vector3 =>
    new THREE.Vector3(
      (cov[0] ?? 0) * v.x + (cov[1] ?? 0) * v.y + (cov[2] ?? 0) * v.z,
      (cov[3] ?? 0) * v.x + (cov[4] ?? 0) * v.y + (cov[5] ?? 0) * v.z,
      (cov[6] ?? 0) * v.x + (cov[7] ?? 0) * v.y + (cov[8] ?? 0) * v.z,
    );
  let axisU = new THREE.Vector3(1, 0, 0);
  for (let iter = 0; iter < 24; iter += 1) {
    const next = applyCov(axisU);
    if (next.lengthSq() < 1e-18) break;
    next.normalize();
    if (next.distanceToSquared(axisU) < 1e-10 || next.distanceToSquared(axisU.clone().negate()) < 1e-10) {
      axisU = next;
      break;
    }
    axisU = next;
  }
  if (axisU.lengthSq() < 1e-12) axisU.set(1, 0, 0);
  axisU.normalize();
  let seed = Math.abs(axisU.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
  let axisV = seed.sub(axisU.clone().multiplyScalar(seed.dot(axisU)));
  if (axisV.lengthSq() < 1e-12) axisV.set(0, 1, 0);
  axisV.normalize();
  for (let iter = 0; iter < 16; iter += 1) {
    let next = applyCov(axisV);
    next.sub(axisU.clone().multiplyScalar(next.dot(axisU)));
    if (next.lengthSq() < 1e-18) break;
    next.normalize();
    axisV = next;
  }
  return [axisU, axisV];
}

/** Compute and set the `uv` attribute for `mode`; no-op without positions. */
export function applyUvMapping(geo: THREE.BufferGeometry, mode: UvMappingMode): void {
  const posAttr = geo.getAttribute("position") as THREE.BufferAttribute | undefined;
  if (!posAttr || posAttr.count === 0) return;
  const positions = posAttr.array as Float32Array;
  const count = posAttr.count;
  geo.computeBoundingBox();
  const box = geo.boundingBox ?? new THREE.Box3();
  const { min, max } = box;
  const rangeX = max.x - min.x;
  const rangeY = max.y - min.y;
  const rangeZ = max.z - min.z;
  const center = box.getCenter(new THREE.Vector3());
  const maxRadius = Math.max(rangeX, rangeY, rangeZ) / 2 || 1;
  const normalAttr = geo.getAttribute("normal") as THREE.BufferAttribute | undefined;
  const hasNormals = !!normalAttr && normalAttr.count === count;
  const [axisU, axisV] =
    mode === "surface" ? principalAxes(positions, count) : [new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 1, 0)];
  const rel = new THREE.Vector3();
  let projUMin = Infinity;
  let projUMax = -Infinity;
  let projVMin = Infinity;
  let projVMax = -Infinity;
  const projU = new Float32Array(count);
  const projV = new Float32Array(count);
  if (mode === "surface") {
    for (let i = 0; i < count; i += 1) {
      rel.set(
        (positions[i * 3] ?? 0) - center.x,
        (positions[i * 3 + 1] ?? 0) - center.y,
        (positions[i * 3 + 2] ?? 0) - center.z,
      );
      projU[i] = rel.dot(axisU);
      projV[i] = rel.dot(axisV);
      projUMin = Math.min(projUMin, projU[i] ?? 0);
      projUMax = Math.max(projUMax, projU[i] ?? 0);
      projVMin = Math.min(projVMin, projV[i] ?? 0);
      projVMax = Math.max(projVMax, projV[i] ?? 0);
    }
  }

  const uv = new Float32Array(count * 2);
  for (let i = 0; i < count; i += 1) {
    const x = positions[i * 3] ?? 0;
    const y = positions[i * 3 + 1] ?? 0;
    const z = positions[i * 3 + 2] ?? 0;
    let u = 0.5;
    let v = 0.5;
    switch (mode) {
      case "planar":
        u = norm01(x, min.x, rangeX);
        v = norm01(y, min.y, rangeY);
        break;
      case "box": {
        let nx = 0;
        let ny = 0;
        let nz = 1;
        if (hasNormals && normalAttr) {
          nx = normalAttr.getX(i);
          ny = normalAttr.getY(i);
          nz = normalAttr.getZ(i);
        }
        const ax = Math.abs(nx);
        const ay = Math.abs(ny);
        const az = Math.abs(nz);
        if (ax >= ay && ax >= az) {
          u = norm01(y, min.y, rangeY);
          v = norm01(z, min.z, rangeZ);
        } else if (ay >= az) {
          u = norm01(x, min.x, rangeX);
          v = norm01(z, min.z, rangeZ);
        } else {
          u = norm01(x, min.x, rangeX);
          v = norm01(y, min.y, rangeY);
        }
        break;
      }
      case "cylindrical":
        u = Math.atan2(y - center.y, x - center.x) / (Math.PI * 2) + 0.5;
        v = norm01(z, min.z, rangeZ);
        break;
      case "spherical": {
        u = Math.atan2(y - center.y, x - center.x) / (Math.PI * 2) + 0.5;
        const dy = y - center.y;
        const dz = z - center.z;
        const dx = x - center.x;
        const r = Math.hypot(dx, dy, dz) || maxRadius;
        v = Math.acos(THREE.MathUtils.clamp(dz / r, -1, 1)) / Math.PI;
        break;
      }
      case "surface":
        u = norm01(projU[i] ?? 0, projUMin, projUMax - projUMin);
        v = norm01(projV[i] ?? 0, projVMin, projVMax - projVMin);
        break;
    }
    uv[i * 2] = u;
    uv[i * 2 + 1] = v;
  }
  const attr = new THREE.BufferAttribute(uv, 2);
  attr.needsUpdate = true;
  geo.setAttribute("uv", attr);
  geo.userData.uvMapping = mode;
}

/** Remove computed UVs (used by ClearMapping on a live geometry). */
export function clearUvMapping(geo: THREE.BufferGeometry): void {
  if (geo.getAttribute("uv")) geo.deleteAttribute("uv");
  delete geo.userData.uvMapping;
}

/**
 * Wireframe mapping-widget gizmo sized to `box`, shaped by `mode`
 * (box / planar grid / open cylinder / wireframe sphere / subdivided box).
 */
export function buildMappingWidget(
  box: THREE.Box3,
  mode: UvMappingMode,
  color: string | number = 0xffd84d,
): THREE.Group {
  const group = new THREE.Group();
  group.name = `mappingWidget_${mode}`;
  const size = box.getSize(new THREE.Vector3());
  const center = box.getCenter(new THREE.Vector3());
  const w = Math.max(size.x, 1e-3);
  const h = Math.max(size.y, 1e-3);
  const d = Math.max(size.z, 1e-3);
  const mat = new THREE.MeshBasicMaterial({
    color,
    wireframe: true,
    transparent: true,
    opacity: 0.55,
    depthTest: false,
  });
  let geo: THREE.BufferGeometry;
  switch (mode) {
    case "planar":
      geo = new THREE.PlaneGeometry(w, h, 10, 10);
      group.position.copy(center);
      break;
    case "cylindrical": {
      const r = Math.max(Math.hypot(w, h) / 2, 1e-3);
      geo = new THREE.CylinderGeometry(r, r, d, 24, 6, true);
      geo.rotateX(Math.PI / 2);
      group.position.copy(center);
      break;
    }
    case "spherical": {
      const r = Math.max(Math.max(w, h, d) / 2, 1e-3);
      geo = new THREE.SphereGeometry(r, 20, 14);
      group.position.copy(center);
      break;
    }
    case "surface":
      geo = new THREE.BoxGeometry(w, h, d, 4, 4, 4);
      group.position.copy(center);
      break;
    case "box":
    default:
      geo = new THREE.BoxGeometry(w, h, d);
      group.position.copy(center);
      break;
  }
  const mesh = new THREE.Mesh(geo, mat);
  mesh.name = "mappingWidget_wire";
  mesh.renderOrder = 40;
  group.add(mesh);
  group.userData.uvMapping = mode;
  return group;
}
