import type { LayoutMode } from "./types";

const key = "tomo.workbench.layout.v1";

export function readLayoutPreference(): LayoutMode {
  try {
    const mode = localStorage.getItem(key);
    if (mode === "viewport" || mode === "blueprint" || mode === "split") return mode;
  } catch {
    // Private or sandboxed windows may deny access to storage.
  }
  return "viewport";
}

export function rememberLayoutPreference(mode: LayoutMode): void {
  try {
    localStorage.setItem(key, mode);
  } catch {
    // Layout changes must still work for this session.
  }
}
