import { useSyncExternalStore } from "react";
import type { InteractionProfile } from "../viewport/interactionProfile";

// Navigation belongs to the person, never to the project or its undo history.
const key = "tomo3d.viewportInteraction.v1";
const listeners = new Set<() => void>();
function read(): InteractionProfile {
  try { return localStorage.getItem(key) === "sketchup" ? "sketchup" : "rhino"; }
  catch { return "rhino"; }
}
let current = read();
function update(next: InteractionProfile) {
  if (next === current) return;
  current = next;
  listeners.forEach(notify => notify());
}
function onStorage(event: StorageEvent) {
  if (event.key === key || event.key === null) update(read());
}
function subscribe(notify: () => void) {
  listeners.add(notify);
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(notify);
    if (!listeners.size) window.removeEventListener("storage", onStorage);
  };
}
export function setViewportInteractionProfile(next: InteractionProfile): boolean {
  let persisted = true;
  try { localStorage.setItem(key, next); }
  catch { persisted = false; }
  update(next);
  return persisted;
}
export const viewportInteractionProfile = () => current;
export const useViewportInteractionProfile = () => useSyncExternalStore(subscribe, viewportInteractionProfile);
