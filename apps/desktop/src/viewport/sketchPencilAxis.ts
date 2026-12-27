import { Vector3, type Camera, type Ray, type Vector2 } from "three";
import { worldAxisPoint, type WorldAxis } from "./sketchAxis";
import type { Pt } from "../core/geometry/math";

const AXES = [0,1,2] as const;
const ENTER_PX = 6;
const MIN_TRAVEL_PX = 8;
const MIN_WIN_PX = 1.25;
export const PENCIL_AXIS_COLORS = [0xef4444,0x22c55e,0x3b82f6] as const;

/** A distant smart point can produce a polar guide far outside the pencil
 * aperture, particularly after zooming in an orthographic view. */
export function pencilGuideInRange(point:Pt,cursor:Vector2,camera:Camera,
    {width,height}:{width:number;height:number}){
  const p=new Vector3(...point).project(camera);
  return Math.abs(p.z)<=1 && Math.hypot((p.x-cursor.x)*width/2,(p.y-cursor.y)*height/2)<=ENTER_PX;
}

export function visibleSketchAxisPoint(point: Pt, camera: Camera): boolean {
  const p = new Vector3(...point).project(camera);
  return [p.x,p.y,p.z].every(Number.isFinite) && p.z >= -1 && p.z <= 1;
}

/** Grid Snap spaces lengths along the acquired axis without moving its anchor.
 * An ordinary Grid OSnap is only a planar fallback, not a constraint. */
export function pencilAxisGridPoint(anchor: Pt, axis: WorldAxis, point: Pt, spacing: number): Pt | null {
  if (!(spacing > 0 && Number.isFinite(spacing))) return point;
  const delta=point[axis]-anchor[axis];
  const at=anchor[axis]+Math.sign(delta)*Math.round(Math.abs(delta)/spacing)*spacing;
  if (!Number.isFinite(at)) return null;
  const output: Pt=[...anchor];
  output[axis]=at;
  return output;
}

/** Compare the real screen projections of three world-axis ray solutions.
 * The blue axis gets a true 3D solution rather than a point on the grid. */
export function inferSketchPencilAxis(anchor: Pt, cursor: Vector2, ray: Ray, camera: Camera,
    {width,height}: {width:number; height:number}) {
  if (!(width>0 && height>0 && [width,height,cursor.x,cursor.y].every(Number.isFinite))) return null;
  const anchorNdc = new Vector3(...anchor).project(camera);
  if (![anchorNdc.x,anchorNdc.y,anchorNdc.z].every(Number.isFinite) || Math.abs(anchorNdc.z)>1) return null;
  const px = (a: {x:number;y:number}, b: {x:number;y:number}) =>
    Math.hypot((a.x-b.x)*width*.5,(a.y-b.y)*height*.5);
  if (px(anchorNdc,cursor) < MIN_TRAVEL_PX) return null;
  let best: {axis:WorldAxis;point:Pt;score:number} | null = null;
  let runnerUp = Infinity;
  for (const axis of AXES) {
    const point=worldAxisPoint(anchor,axis,ray);
    if (!point) continue;
    const onScreen=new Vector3(...point).project(camera);
    if (![onScreen.x,onScreen.y,onScreen.z].every(Number.isFinite) || Math.abs(onScreen.z)>1 ||
        px(anchorNdc,onScreen)<MIN_TRAVEL_PX) continue;
    const score=px(onScreen,cursor);
    if (score>ENTER_PX) continue;
    if (!best || score<best.score) {
      runnerUp=best?.score ?? Infinity;
      best={axis,point,score};
    } else runnerUp=Math.min(runnerUp,score);
  }
  return best && runnerUp-best.score>=MIN_WIN_PX ? {axis:best.axis, point:best.point} : null;
}
