import { isCommandImeKey } from "../rhino/commandPhysicalKeys";

type SketchKey = Pick<KeyboardEvent, "key"> & Partial<Pick<KeyboardEvent,
  "code" | "keyCode" | "isComposing" | "defaultPrevented" | "repeat" |
  "metaKey" | "ctrlKey" | "altKey" | "shiftKey">>;

// A viewport shortcut must start a picker, never apply a default dimension.
export function sketchKey(e: SketchKey, state: "idle" | "drawing" | "busy") {
  if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey || isCommandImeKey(e)) return null;
  if (e.key === " ") return state === "drawing" && !e.repeat ? "cancelDrawing" : "consume";
  if (state === "busy") return null;
  const key = e.key.toLowerCase();
  const tool = key === "l" ? "Line" : key === "r" ? "Rectangle" : key === "c" ? "Circle" : null;
  if (!tool) return null;
  if (e.repeat) return "consume";
  return state === "idle" ? tool : null;
}
