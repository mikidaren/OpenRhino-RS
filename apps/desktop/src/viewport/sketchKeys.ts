import { isCommandImeKey } from "../rhino/commandPhysicalKeys";
import type { InteractiveSessionState } from "../types/blueprint";

type SketchKey = Pick<KeyboardEvent, "key"> & Partial<Pick<KeyboardEvent,
  "code" | "keyCode" | "isComposing" | "defaultPrevented" | "repeat" |
  "metaKey" | "ctrlKey" | "altKey" | "shiftKey">>;

const tools: ReadonlyMap<string, string> = new Map([
  ["l", "Line"], ["r", "Rectangle"], ["c", "Circle"], ["a", "Arc"],
  ["m", "Move"], ["q", "Rotate"], ["s", "Scale"], ["f", "Offset"],
  ["t", "Distance"], ["e", "Delete"], ["g", "Group"], ["p", "PushPull"],
] as const);
const toolNames = new Set(tools.values());
export const isSketchViewportTool = (name: string) => toolNames.has(name);

/** An unanchored Pencil is ready, but owns no unconfirmed edge. */
export function canSketchPullReplace(session: Pick<InteractiveSessionState,"commandName"|"sketchPencil"|"pickedPoints"> | null | undefined) {
  return session?.commandName==="Line" && !!session.sketchPencil && session.pickedPoints.length===0;
}

// A viewport shortcut must start a picker, never apply a default dimension.
export function sketchKey(e: SketchKey, state: "idle" | "drawing" | "busy") {
  if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isCommandImeKey(e)) return null;
  if (e.shiftKey) {
    if (e.key.toLowerCase() !== "z" || state === "busy") return null;
    return e.repeat ? "consume" : "ZoomExtents";
  }
  if (e.key === " ") return state === "drawing" && !e.repeat ? "cancelDrawing" : "consume";
  if (state === "busy") return null;
  if (e.key.toLowerCase() === "b") return e.repeat ? "consume" : "materials";
  if (e.key.toLowerCase() === "k") return e.repeat ? "consume" : "toggleXRay";
  const tool = tools.get(e.key.toLowerCase());
  if (!tool) return null;
  if (e.repeat) return "consume";
  return tool;
}
