import type { Camera } from "three";
import type { PaneRect } from "./osnap";

/** Pose alone misses orthographic wheel zoom; pane origin matters in four-view. */
export function pickViewKey(camera:Camera,pane:PaneRect):string {
  const p=camera.position,q=camera.quaternion;
  return [pane.left,pane.top,pane.width,pane.height,p.x,p.y,p.z,q.x,q.y,q.z,q.w,
    ...camera.projectionMatrix.elements].join(",");
}

export function shortNavigationClick(
  down:{navigationDragged:boolean;ctrlKey:boolean;shiftKey:boolean},distance:number,
) {
  return !down.navigationDragged && distance<4 && !down.ctrlKey && !down.shiftKey;
}
