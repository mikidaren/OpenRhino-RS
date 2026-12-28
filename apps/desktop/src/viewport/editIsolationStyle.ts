import * as THREE from "three";

/** SketchUp-style pale cool-gray veil applied to objects outside an active group/block edit context. */
export const EDIT_VEIL_COLOR = 0xdbe1e8;
export const EDIT_VEIL_EDGE_COLOR = 0xa3adb8;
export const EDIT_VEIL_OPACITY = 0.28;
export const EDIT_VEIL_EDGE_OPACITY = 0.26;
export const EDIT_BOX_COLOR = 0x64748b;

const VEIL_THREE_COLOR = new THREE.Color(EDIT_VEIL_COLOR);

/** Apply the pale light-gray translucent veil to a cloned or dedicated surface/line/point material. */
export function applyEditVeilToMaterial(mat: THREE.Material, isEdgeOrLine: boolean): void {
  if (isEdgeOrLine || mat instanceof THREE.LineBasicMaterial || mat instanceof THREE.PointsMaterial) {
    if ("color" in mat && mat.color instanceof THREE.Color) {
      mat.color.setHex(EDIT_VEIL_EDGE_COLOR);
    }
    mat.transparent = true;
    mat.opacity = Math.min(mat.opacity, EDIT_VEIL_EDGE_OPACITY);
    mat.depthWrite = false;
    mat.needsUpdate = true;
    return;
  }
  if (mat instanceof THREE.MeshStandardMaterial) {
    mat.color.lerp(VEIL_THREE_COLOR, 0.78);
    mat.emissive.setHex(EDIT_VEIL_COLOR);
    mat.emissiveIntensity = 0.16;
    mat.roughness = 0.92;
    mat.metalness = 0;
  } else if ("color" in mat && mat.color instanceof THREE.Color) {
    mat.color.lerp(VEIL_THREE_COLOR, 0.78);
  }
  mat.transparent = true;
  mat.opacity = Math.min(mat.opacity, EDIT_VEIL_OPACITY);
  mat.depthWrite = false;
  mat.needsUpdate = true;
}

/** Build a non-pickable SketchUp-style dashed bounding box around the active edit context. */
export function buildEditContextBox(bounds: THREE.Box3): THREE.LineSegments {
  const box = bounds.clone();
  const size = box.getSize(new THREE.Vector3());
  const maxDim = Math.max(size.x, size.y, size.z, 1);
  const pad = Math.min(maxDim * 0.015, 0.25);
  box.expandByScalar(pad);
  const { min, max } = box;
  const corners = [
    new THREE.Vector3(min.x, min.y, min.z),
    new THREE.Vector3(max.x, min.y, min.z),
    new THREE.Vector3(max.x, max.y, min.z),
    new THREE.Vector3(min.x, max.y, min.z),
    new THREE.Vector3(min.x, min.y, max.z),
    new THREE.Vector3(max.x, min.y, max.z),
    new THREE.Vector3(max.x, max.y, max.z),
    new THREE.Vector3(min.x, max.y, max.z),
  ];
  const pairs: THREE.Vector3[] = [
    corners[0], corners[1], corners[1], corners[2], corners[2], corners[3], corners[3], corners[0],
    corners[4], corners[5], corners[5], corners[6], corners[6], corners[7], corners[7], corners[4],
    corners[0], corners[4], corners[1], corners[5], corners[2], corners[6], corners[3], corners[7],
  ];
  const geometry = new THREE.BufferGeometry().setFromPoints(pairs);
  const dash = Math.max(maxDim * 0.025, 0.05);
  const material = new THREE.LineDashedMaterial({
    color: EDIT_BOX_COLOR,
    transparent: true,
    opacity: 0.72,
    dashSize: dash,
    gapSize: dash * 0.65,
    depthWrite: false,
  });
  const lines = new THREE.LineSegments(geometry, material);
  lines.computeLineDistances();
  lines.name = "GroupEditContextBox";
  lines.renderOrder = 20;
  lines.raycast = () => {};
  return lines;
}
