import type { Camera } from "three";
import type { PaneRect } from "./osnap";

/** Pose alone misses orthographic wheel zoom; pane origin matters in four-view. */
export function pickViewKey(camera:Camera,pane:PaneRect):string {
  const p=camera.position,q=camera.quaternion;
  return [pane.left,pane.top,pane.width,pane.height,p.x,p.y,p.z,q.x,q.y,q.z,q.w,
    ...camera.projectionMatrix.elements].join(",");
}

/** Selection casts a fresh ray/frustum. Idle OrbitControls can round-trip the
 * pose through spherical coordinates every rendered frame. Compare against the
 * fixed press (never the last move); pane and projection must still be exact.
 * Cached point/ray reuse must continue comparing the unmodified key by identity. */
export function sameSelectionView(press:string|undefined,current:string):boolean {
  if(!press||!current)return false;
  if(press===current)return true;
  const a=press.split(","),b=current.split(",");
  if(a.length!==27||b.length!==27)return false;
  return a.every((part,i)=>{
    if(part===b[i])return true;
    if(i<4||i>=11)return false;
    const x=Number(part),y=Number(b[i]);
    // Cap world-position allowance even far from the origin; camera only,
    // never model coordinates, IDs, revision, projection or canvas bounds.
    const scale=i<7?Math.min(1024,Math.max(1,Math.abs(x))):1;
    return Number.isFinite(x)&&Number.isFinite(y)&&Math.abs(x-y)<=64*Number.EPSILON*scale;
  });
}

export function shortNavigationClick(
  down:{navigationDragged:boolean;ctrlKey:boolean;shiftKey:boolean},distance:number,
) {
  return !down.navigationDragged && distance<4 && !down.ctrlKey && !down.shiftKey;
}
