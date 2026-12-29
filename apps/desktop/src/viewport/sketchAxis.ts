import type { InteractiveSessionState } from "../types/blueprint";
import type { Ray } from "three";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";

export type WorldAxis = 0 | 1 | 2;
export type SketchAxisLock = { session: InteractiveSessionState; axis: WorldAxis; source?: "arrow" | "shift" } |
  {session:InteractiveSessionState; axis?:undefined; source:"reference"; direction:Pt; hold:boolean;
   isCurrent():boolean; resolve(x:number,y:number,pane:import("../types/blueprint").CameraPreset):Pt|null};
type Pt = [number, number, number];
type ArrowEvent = Pick<KeyboardEvent, "key"> & Partial<Pick<KeyboardEvent, "ctrlKey" | "metaKey" |
  "altKey" | "shiftKey" | "repeat" | "defaultPrevented" | "isComposing" | "keyCode">>;

export function axisForKey(event: ArrowEvent): WorldAxis | null {
  if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || event.repeat ||
      event.defaultPrevented || isCommandImeKey(event)) return null;
  switch (event.key) {
    case "ArrowRight": return 0;
    case "ArrowLeft": return 1;
    case "ArrowUp": return 2;
    default: return null;
  }
}

export function wantsSketchReferenceKey(event: ArrowEvent) {
  return event.key === "ArrowDown" && !event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey &&
    !event.repeat && !event.defaultPrevented && !isCommandImeKey(event);
}

export function wantsSketchInferenceShift(event: ArrowEvent) {
  return event.key === "Shift" && !event.ctrlKey && !event.metaKey && !event.altKey &&
    !event.repeat && !event.defaultPrevented && !isCommandImeKey(event);
}

const AXIS_LOCK_COMMANDS = new Set(["Line", "Polyline", "Move", "Copy", "Scale1D", "Distance", "Rectangle", "Circle", "Arc", "PushPull"]);

export function canLockAxis(session: {
  commandName: string; pickedPoints: Pt[]; options: Record<string, string>;
  facePlane?: unknown; componentTransform?: unknown; unitCell?: unknown;
}) {
  return AXIS_LOCK_COMMANDS.has(session.commandName) &&
    session.pickedPoints.length > 0 && !session.facePlane && !session.componentTransform &&
    !session.unitCell && session.options.__selecting !== "Yes";
}

/** Closest point on the world axis through the last vertex to a normalized
 * camera ray. An end-on axis cannot determine depth; never invent a length. */
export function worldAxisPoint(base: Pt, axis: WorldAxis, ray: Ray): Pt | null {
  const d = ray.direction;
  const along = d.getComponent(axis);
  const denom = 1 - along * along;
  if (denom < 1e-6) return null;
  const offset = ray.origin.clone().sub({ x: base[0], y: base[1], z: base[2] });
  const projection = offset.dot(d);
  const length = (offset.getComponent(axis) - along * projection) / denom;
  const result: Pt = [...base];
  result[axis] += length;
  // A perspective view down the axis can yield a spurious solution at
  // the eye even for an off-centre pixel. Tolerate roundoff, not that pick.
  const depth = length * along - projection;
  return depth > 1e-8 * Math.max(1, offset.length()) && result.every(Number.isFinite) ? result : null;
}


// Guard direct-distance input: the ordinary zero-vector fallback is +X,
// which would silently draw along a different axis on a blocked Z preview.
export function validAxisPreview(base: Pt, point: Pt, axis: WorldAxis) {
  return point.every((n,i) => Number.isFinite(n) && (i === axis ? Math.abs(n-base[i]!) > 1e-12 : n === base[i]));
}


export function validSketchLockPreview(base:Pt,point:Pt,lock:SketchAxisLock) {
  if (lock.source!=="reference") return validAxisPreview(base,point,lock.axis);
  if (!lock.isCurrent()) return false;
  const dx=point[0]-base[0],dy=point[1]-base[1],dz=point[2]-base[2];
  const distance=Math.hypot(dx,dy,dz);
  if (!(Number.isFinite(distance) && distance>1e-12)) return false;
  const [x,y,z]=lock.direction;
  return Math.hypot(dy*z-dz*y,dz*x-dx*z,dx*y-dy*x)<=Math.max(1e-10,distance*1e-10);
}
