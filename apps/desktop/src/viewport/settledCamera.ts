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

/** Snapshot the actual rendered pose against a fixed baseline. OrbitControls
 * can recompute an identical visible pose by a few binary64 ULPs each frame
 * (observed 7e-15m / 2e-16 quaternion). Do not invalidate a genuine GPU
 * result for that numerical noise. These are the existing physical settled
 * camera bounds, not a rolling comparison: translation beyond 1nm or any
 * rotation/matrix term beyond 1e-10 revokes the capture. Projection is exact. */
export function captureRenderedCameraPoseV2(camera:Camera):()=>boolean{
  const position=camera.position.clone(),rotation=camera.quaternion.clone();
  const world=camera.matrixWorld.clone(),projection=camera.projectionMatrix.clone();
  const within=(a:number,b:number,limit:number)=>Number.isFinite(a)&&Number.isFinite(b)&&Math.abs(a-b)<limit;
  return ()=>{
    const q=camera.quaternion;
    return position.distanceToSquared(camera.position)<1e-18&&
      within(rotation.x,q.x,1e-10)&&within(rotation.y,q.y,1e-10)&&
      within(rotation.z,q.z,1e-10)&&within(rotation.w,q.w,1e-10)&&
      world.elements.every((value,i)=>within(value,camera.matrixWorld.elements[i]!,i>=12&&i<=14?1e-9:1e-10))&&
      projection.equals(camera.projectionMatrix);
  };
}
