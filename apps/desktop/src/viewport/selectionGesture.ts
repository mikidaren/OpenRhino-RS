import type { InteractionProfile } from "./interactionProfile";

type Mode = "replace"|"add"|"remove"|"toggle";

type SelectionKeys = {shiftKey:boolean;ctrlKey:boolean};

/** The active selection tool owns component post-selection in either profile.
 * Idle Ctrl+Shift is a Rhino sub-object shortcut, not SketchUp subtraction. */
export function isSubObjectPick(keys:SelectionKeys,profile:InteractionProfile,postSelect:boolean) {
  return postSelect || (profile==="rhino" && keys.ctrlKey && keys.shiftKey);
}

export function sketchUpSelectModifier(keys:{ctrlKey:boolean;altKey:boolean},macOS:boolean) {
  return macOS ? keys.altKey : keys.ctrlKey;
}

/** In SketchUp keys.ctrlKey is the normalized Ctrl (Win/Linux) / Option (Mac). */
export function selectionMode(keys:SelectionKeys,hit=true,profile:InteractionProfile="rhino"):Mode|null {
  if (!hit && (keys.shiftKey || keys.ctrlKey)) return null;
  if(profile==="sketchup") {
    return keys.shiftKey ? (keys.ctrlKey ? "remove" : "toggle") : keys.ctrlKey ? "add" : "replace";
  }
  return keys.shiftKey ? "add" : keys.ctrlKey ? "remove" : "replace";
}

/** Inputs are already expanded for blocks and groups by the caller. */
export function updateMeshIds(previous:readonly string[],hits:readonly string[],mode:Mode,
  locked:ReadonlySet<string>,hidden:ReadonlySet<string>,deleted:ReadonlySet<string>,curves:ReadonlySet<string>) {
  const result=new Set(mode==="replace" ? [] : previous);
  for (const id of new Set(hits)) {
    if (locked.has(id) || hidden.has(id) || deleted.has(id) || curves.has(id)) continue;
    if (mode==="remove" || (mode==="toggle" && result.has(id))) result.delete(id);
    else result.add(id);
  }
  return [...result];
}
