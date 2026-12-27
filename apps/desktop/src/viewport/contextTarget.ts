import type { ViewportContextCommand } from "./viewportContext";

export type ContextSelection = { meshIds: readonly string[]; curveIds: readonly string[] };
type NonObject = { kind: "view" } | { kind: "blocked" } | { kind: "exact" };

// Resolve the frontmost object and expand its group/block before planning.
// A locked foreground, component handle or ambiguous hit is blocked, not blank.
export type ContextTarget = NonObject | {
  kind: "picked"; type: "mesh" | "curve"; id: string; owner: ContextSelection;
};
export type ContextPlan = NonObject | {
  kind: "picked"; action: "keep" | "replace"; selection: ContextSelection;
};

export const VIEW_CONTEXT_COMMANDS: readonly ViewportContextCommand[] = ["Show", "ZoomExtents", "UndoView"];
export const OBJECT_CONTEXT_COMMANDS: readonly ViewportContextCommand[] = [
  "Group", "Ungroup", "Hide", "Lock", "Delete", "ZoomSelected", "SelNone",
];

function valid(ids: readonly string[]) {
  return ids.every(id => id.trim().length > 0) && new Set(ids).size === ids.length;
}

function contains(selection: ContextSelection, owner: ContextSelection) {
  const meshes = new Set(selection.meshIds);
  const curves = new Set(selection.curveIds);
  return owner.meshIds.every(id => meshes.has(id)) && owner.curveIds.every(id => curves.has(id));
}

export function planContextTarget(target: ContextTarget, selected: ContextSelection): ContextPlan {
  if (target.kind !== "picked") return target;
  const { owner, type, id } = target;
  const ids = type === "mesh" ? owner.meshIds : owner.curveIds;
  if (!ids.includes(id) || !valid(owner.meshIds) || !valid(owner.curveIds)
      || !valid(selected.meshIds) || !valid(selected.curveIds)) return { kind: "blocked" };

  const keep = contains(selected, owner);
  const scope = keep ? selected : owner;
  return {
    kind: "picked", action: keep ? "keep" : "replace",
    selection: { meshIds: [...scope.meshIds], curveIds: [...scope.curveIds] },
  };
}

// Check again when invoking the command. An uncommitted replacement or stale
// selection must not silently authorize a different target. Drop plans on file change.
export function contextTargetCommands(plan: ContextPlan, live: ContextSelection, liveExact = false): ViewportContextCommand[] {
  if (plan.kind === "view") return [...VIEW_CONTEXT_COMMANDS];
  if (plan.kind === "exact") return liveExact ? [...OBJECT_CONTEXT_COMMANDS] : [];
  if (plan.kind !== "picked") return [];
  const { selection } = plan;
  if (live.meshIds.length !== selection.meshIds.length || live.curveIds.length !== selection.curveIds.length
      || !contains(live, selection)) return [];
  return [...OBJECT_CONTEXT_COMMANDS];
}
