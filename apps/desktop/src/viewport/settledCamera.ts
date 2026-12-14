import { Matrix4, Quaternion, Vector3, type Camera } from "three";

/** Pane cameras are root objects. Check after controls.update(): damping can
 * still move them after OrbitControls stops sending change events. Ignore
 * roundoff against a fixed baseline, never accumulate sub-threshold drift. */
export function createCameraSettledCheck() {
  let last: Camera | undefined;
  const position = new Vector3(), rotation = new Quaternion(), projection = new Matrix4();
  return (camera: Camera): boolean => {
    const q = camera.quaternion;
    if (last === camera && position.distanceToSquared(camera.position) < 1e-18 &&
        Math.abs(rotation.x - q.x) < 1e-10 && Math.abs(rotation.y - q.y) < 1e-10 &&
        Math.abs(rotation.z - q.z) < 1e-10 && Math.abs(rotation.w - q.w) < 1e-10 &&
        projection.equals(camera.projectionMatrix)) return true;
    last = camera;
    position.copy(camera.position);
    rotation.copy(q);
    projection.copy(camera.projectionMatrix);
    return false;
  };
}
