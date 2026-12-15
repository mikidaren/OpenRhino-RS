import type { InteractiveSessionState } from "../types/blueprint";
import type { Ray } from "three";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";

export type WorldAxis = 0 | 1 | 2;
export type SketchAxisLock = { session: InteractiveSessionState; axis: WorldAxis; source?: "arrow" | "shift" };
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

export function wantsSketchInferenceShift(event: ArrowEvent) {
  return event.key === "Shift" && !event.ctrlKey && !event.metaKey && !event.altKey &&
    !event.repeat && !event.defaultPrevented && !isCommandImeKey(event);
}

export function canLockAxis(session: {
  commandName: string; pickedPoints: Pt[]; options: Record<string, string>;
  facePlane?: unknown; componentTransform?: unknown; unitCell?: unknown;
}) {
  return (session.commandName === "Line" || session.commandName === "Polyline") &&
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
