import { buildInstancedScene, toInstancedGLB } from "openskp";

// OpenSKP already emits glTF metres and Y-up. Do not apply the STEP rotation.
export function sketchUpAsset(bytes: Uint8Array) {
  const scene = buildInstancedScene(bytes);
  const glb = toInstancedGLB(scene, { textures: true });
  return glb.slice().buffer as ArrayBuffer;
}
