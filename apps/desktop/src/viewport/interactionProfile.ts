import { MOUSE } from "three";

export type InteractionProfile = "rhino" | "sketchup";

// OrbitControls swaps ROTATE and PAN on Shift. Map only the unmodified
// button, leaving wheel zoom and any active drawing tool untouched.
export function middleMouseButton(profile?: InteractionProfile): MOUSE {
  return profile === "sketchup" ? MOUSE.ROTATE : MOUSE.PAN;
}

export function rightMouseButton(profile: InteractionProfile | undefined, perspective: boolean): MOUSE | null {
  if (profile === "sketchup") return null;
  return perspective ? MOUSE.ROTATE : MOUSE.PAN;
}

export function opensMiddlePopup(profile?: InteractionProfile): boolean {
  return profile !== "sketchup";
}

export function shouldCtrlDolly(
  profile: InteractionProfile | undefined, e: Pick<MouseEvent, "button" | "ctrlKey">,
): boolean {
  return profile !== "sketchup" && e.button === 2 && e.ctrlKey;
}

// Only unmodified drags enter the perspective orbit fast path.
export function isOrbitDrag(
  profile: InteractionProfile | undefined,
  e: Pick<MouseEvent, "button" | "shiftKey" | "ctrlKey" | "metaKey" | "altKey">,
): boolean {
  return e.button === (profile === "sketchup" ? 1 : 2)
    && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey;
}
