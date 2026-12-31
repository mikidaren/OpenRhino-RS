import { shortNavigationClick } from "./navigationPick";
import type { InteractionProfile } from "./interactionProfile";

type RightPress = {
  navigationDragged: boolean; ctrlKey: boolean; shiftKey: boolean; navigationModified?: boolean;
  contextStart?: number; interactionProfile?: InteractionProfile;
};
type RightRelease = Pick<PointerEvent, "timeStamp" | "altKey" | "metaKey" | "ctrlKey" | "shiftKey" | "button">;

// Measured on release, not a timer: a held button may still become an orbit.
export const CONTEXT_HOLD_MS = 500;

export function viewportContextHold(down: any, up: any, distance: number) {
  const delay = down?.interactionProfile === "sketchup" ? 0 : CONTEXT_HOLD_MS;
  const contextStart = down?.contextStart;
  if (!Number.isFinite(contextStart)) return false;
  if (!up || up.button !== 2) return false;
  if (down?.navigationModified || up.altKey || up.metaKey || up.ctrlKey || up.shiftKey) return false;
  if (!Number.isFinite(up.timeStamp)) return false;
  if (!Number.isFinite(distance)) return false;
  return up.timeStamp - contextStart >= delay && shortNavigationClick(down, distance);
}

// Never finish a different tool or repeat a command that ended mid-press.
// In SketchUp mode even an unavailable context menu consumes the click.
export function viewportRightAction(down: any, up: any, distance: number, sameSession: boolean) {
  if (!sameSession) return "none";
  if (!up || up.button !== 2) return "none";
  if (viewportContextHold(down, up, distance)) return "menu";
  if (down?.interactionProfile === "sketchup") return "none";
  // A modifier used anywhere during a short navigation press is not an
  // explicit command confirmation, even when the mouse barely moved.
  if (!down?.navigationModified && !up.altKey && !up.metaKey && !up.ctrlKey && !up.shiftKey &&
      Number.isFinite(distance) && shortNavigationClick(down ?? {}, distance)) return "command";
  const dragged = !!down?.navigationDragged;
  if (dragged || (Number.isFinite(distance) && distance >= 4)) return "refresh";
  return "none";
}

export type ViewportContextCommand =
  | "Group" | "Ungroup" | "Hide" | "Lock" | "Delete" | "Show"
  | "ZoomExtents" | "UndoView" | "ZoomSelected" | "SelNone";
export type ViewportContextPosition = {
  x:number; y:number;
  /** Restore the invoking viewport only after explicit menu dismissal. */
  focusInvoker?: () => void;
};
