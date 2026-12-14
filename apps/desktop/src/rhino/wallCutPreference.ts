import { useSyncExternalStore } from "react";

// Like BIM mode, a local preference. Opening a project or importing an
// options JSON must never opt somebody into an experimental editing tool.
const key = "tomo3d.wallCut.v1";
function read() {
  try {
    const stored = localStorage.getItem(key);
    return stored === null ? import.meta.env.VITE_WALL_CUT === "1" : stored === "1";
  } catch { return false; }
}

const listeners = new Set<() => void>();
let preference = { enabled: read() };
function update(enabled: boolean) {
  if (enabled === preference.enabled) return;
  // New identity prevents re-enabling a gesture started before a revocation.
  preference = { enabled };
  listeners.forEach(notify => notify());
}
function onStorage(event: StorageEvent) {
  if (event.key === key || event.key === null) {
    if (event.newValue !== "1") update(false);
    update(read());
  }
}
function subscribe(notify: () => void) {
  listeners.add(notify);
  window.addEventListener("storage", onStorage);
  update(read());
  return () => {
    listeners.delete(notify);
    if (!listeners.size) window.removeEventListener("storage", onStorage);
  };
}
export function setWallCutEnabled(enabled: boolean) {
  try { localStorage.setItem(key, enabled ? "1" : "0"); }
  catch {
    if (!enabled) update(false);
    return false;
  }
  update(enabled);
  return true;
}
export const wallCutPreference = () => preference;
export const useWallCutPreference = () => useSyncExternalStore(subscribe, wallCutPreference);
