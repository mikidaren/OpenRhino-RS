import * as THREE from "three";
import type { GraphicsQualitySettings } from "./graphicsQuality";

// Called only on already-due LOD ticks. An absent model key forces a walk
// and invalidates the previous result (e.g. selection or transient transform).
export function createSettledLodGate() {
  const world = new THREE.Matrix4();
  const projection = new THREE.Matrix4();
  let lastKey: object | undefined;
  let lastCamera: THREE.Camera | undefined;
  let lastTime = -Infinity, height = 0, small = 0, edge = 0;
  let enabled = false;

  return (now: number, key: object | undefined, camera: THREE.Camera,
    viewportHeight: number, q: GraphicsQualitySettings): boolean => {
    if (!key) {
      lastKey = undefined;
      return true;
    }
    // Compare the actual pose, including sub-threshold control damping.
    camera.updateMatrixWorld(true);
    if (key === lastKey && camera === lastCamera && now - lastTime < 1000 &&
        height === viewportHeight && enabled === q.lodEnabled &&
        small === q.lodSmallFeatureCullPx && edge === q.lodEdgeCullPx &&
        world.equals(camera.matrixWorld) && projection.equals(camera.projectionMatrix)) return false;

    lastKey = key;
    lastCamera = camera;
    lastTime = now;
    height = viewportHeight;
    enabled = q.lodEnabled;
    small = q.lodSmallFeatureCullPx;
    edge = q.lodEdgeCullPx;
    world.copy(camera.matrixWorld);
    projection.copy(camera.projectionMatrix);
    return true;
  };
}
