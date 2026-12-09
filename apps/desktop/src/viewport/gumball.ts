import * as THREE from "three";
import type { GumballMode, GumballTransformDelta } from "../types/blueprint";

export interface GumballSnapshot {
  mode: GumballMode;
  selectedIds: string[];
  selectedCurveIds: string[];
  startPos: THREE.Vector3;
  startQuat: THREE.Quaternion;
  startScale: THREE.Vector3;
  startMatrix: THREE.Matrix4;
  originals: { object: THREE.Object3D; matrix: THREE.Matrix4 }[];
}

/* Apply the live pivot delta (vs. drag start) to every original object. */
export function applyGumballDeltaToOriginals(pivot: THREE.Object3D, snap: GumballSnapshot): void {
  pivot.updateMatrixWorld(true);
  const delta = pivot.matrixWorld.clone().multiply(new THREE.Matrix4().copy(snap.startMatrix).invert());
  const pos = new THREE.Vector3();
  const quat = new THREE.Quaternion();
  const scale = new THREE.Vector3();
  for (const orig of snap.originals) {
    const preview = delta.clone().multiply(orig.matrix);
    preview.decompose(pos, quat, scale);
    orig.object.position.copy(pos);
    orig.object.quaternion.copy(quat);
    orig.object.scale.copy(scale);
  }
}

/* Pure drag-delta computation for the Ctrl-copy-aware Gumball commit.
   Returns null when the drag was trivial (no translate/rotate/scale). */
export function buildGumballTransformDelta(
  snap: GumballSnapshot,
  pivot: THREE.Object3D,
  copy: boolean,
): GumballTransformDelta | null {
  const deltaQuat = pivot.quaternion
    .clone()
    .multiply(snap.startQuat.clone().invert());
  const euler = new THREE.Euler().setFromQuaternion(deltaQuat, "XYZ");
  const rotateDeg: [number, number, number] = [
    THREE.MathUtils.radToDeg(euler.x),
    THREE.MathUtils.radToDeg(euler.y),
    THREE.MathUtils.radToDeg(euler.z),
  ];
  const translateVec = pivot.position.clone().sub(snap.startPos);
  const scale: [number, number, number] = [
    snap.startScale.x !== 0 ? pivot.scale.x / snap.startScale.x : 1,
    snap.startScale.y !== 0 ? pivot.scale.y / snap.startScale.y : 1,
    snap.startScale.z !== 0 ? pivot.scale.z / snap.startScale.z : 1,
  ];
  const nontrivial =
    translateVec.lengthSq() > 1e-12 ||
    Math.abs(rotateDeg[0]) > 1e-6 ||
    Math.abs(rotateDeg[1]) > 1e-6 ||
    Math.abs(rotateDeg[2]) > 1e-6 ||
    Math.abs(scale[0] - 1) > 1e-9 ||
    Math.abs(scale[1] - 1) > 1e-9 ||
    Math.abs(scale[2] - 1) > 1e-9;
  if (!nontrivial) return null;
  const delta: GumballTransformDelta = {
    mode: snap.mode,
    translate: [translateVec.x, translateVec.y, translateVec.z],
    rotateDeg,
    scale,
    pivot: [snap.startPos.x, snap.startPos.y, snap.startPos.z],
    copy,
  };
  return delta;
}

export interface GumballPickRecordLike {
  id: string;
  object: THREE.Object3D;
}

/* Snapshot every selected (non-locked) mesh/curve object's local matrix
   plus the pivot's start transform, taken at Gumball drag start. */
export function buildGumballSnapshot(args: {
  mode: GumballMode;
  pivot: THREE.Object3D;
  pickedMeshes: readonly GumballPickRecordLike[];
  pickedCurves: readonly GumballPickRecordLike[];
}): GumballSnapshot {
  const { pivot, pickedMeshes, pickedCurves } = args;
  pivot.updateMatrixWorld(true);
  const originals = [
    ...pickedMeshes.map((r) => {
      r.object.updateMatrix();
      return { object: r.object as THREE.Object3D, matrix: r.object.matrix.clone() };
    }),
    ...pickedCurves.map((r) => {
      r.object.updateMatrix();
      return { object: r.object as THREE.Object3D, matrix: r.object.matrix.clone() };
    }),
  ];
  return {
    mode: args.mode,
    selectedIds: pickedMeshes.map((r) => r.id),
    selectedCurveIds: pickedCurves.map((r) => r.id),
    startPos: pivot.position.clone(),
    startQuat: pivot.quaternion.clone(),
    startScale: pivot.scale.clone(),
    startMatrix: pivot.matrixWorld.clone(),
    originals,
  };
}
