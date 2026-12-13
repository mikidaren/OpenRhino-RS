type Mode = "replace"|"add"|"remove"|"toggle";

/** Ctrl+Shift sub-object picks are handled before ordinary object gestures. */
export function selectionMode(keys:{shiftKey:boolean;ctrlKey:boolean},hit=true) {
  if (!hit && (keys.shiftKey || keys.ctrlKey)) return null;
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
