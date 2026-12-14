import { shortNavigationClick } from "./navigationPick";

// Measured on release, not a timer: a held button may still become an orbit.
export const CONTEXT_HOLD_MS = 500;

export function viewportContextHold(
  down: { navigationDragged:boolean; ctrlKey:boolean; shiftKey:boolean; contextStart?:number },
  up: Pick<PointerEvent,"timeStamp"|"altKey"|"metaKey"|"ctrlKey"|"shiftKey"|"button">,
  distance:number,
) {
  return down.contextStart !== undefined && up.button === 2 &&
    !up.altKey && !up.metaKey && !up.ctrlKey && !up.shiftKey &&
    up.timeStamp - down.contextStart >= CONTEXT_HOLD_MS && shortNavigationClick(down, distance);
}

export type ViewportContextCommand = "ZoomExtents" | "UndoView" | "ZoomSelected" | "SelNone";
export type ViewportContextPosition = { x:number; y:number };
