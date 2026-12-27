import { shortNavigationClick } from "./navigationPick";
import type { InteractionProfile } from "./interactionProfile";

type RightPress = {
  navigationDragged: boolean; ctrlKey: boolean; shiftKey: boolean;
  contextStart?: number; interactionProfile?: InteractionProfile;
};
type RightRelease = Pick<PointerEvent, "timeStamp" | "altKey" | "metaKey" | "ctrlKey" | "shiftKey" | "button">;

// Measured on release, not a timer: a held button may still become an orbit.
export const CONTEXT_HOLD_MS = 500;

export function viewportContextHold(down: RightPress, up: RightRelease, distance: number) {
  const delay = down.interactionProfile === "sketchup" ? 0 : CONTEXT_HOLD_MS;
  return down.contextStart !== undefined && up.button === 2 &&
    !up.altKey && !up.metaKey && !up.ctrlKey && !up.shiftKey &&
    up.timeStamp - down.contextStart >= delay && shortNavigationClick(down, distance);
}

// Never finish a different tool or repeat a command that ended mid-press.
// In SketchUp mode even an unavailable context menu consumes the click.
export function viewportRightAction(down: RightPress, up: RightRelease, distance: number, sameSession: boolean) {
  if (!sameSession || up.button !== 2) return "none";
  if (viewportContextHold(down, up, distance)) return "menu";
  if (down.interactionProfile === "sketchup") return "none";
  if (shortNavigationClick(down, distance)) return "command";
  return down.navigationDragged || distance >= 4 ? "refresh" : "none";
}

export type ViewportContextCommand =
  | "Group" | "Ungroup" | "Hide" | "Lock" | "Delete" | "Show"
  | "ZoomExtents" | "UndoView" | "ZoomSelected" | "SelNone";
export type ViewportContextPosition = {
  x:number; y:number;
  /** Restore the invoking viewport only after explicit menu dismissal. */
  focusInvoker?: () => void;
};
