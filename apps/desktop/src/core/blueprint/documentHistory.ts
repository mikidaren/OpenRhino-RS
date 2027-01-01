import type { BlueprintGraph } from "../../types/blueprint";

export const BLUEPRINT_HISTORY_LIMIT = 50;

export interface BlueprintHistoryState<T = BlueprintGraph> {
  past: T[];
  future: T[];
}

export function createBlueprintHistory<T = BlueprintGraph>(): BlueprintHistoryState<T> {
  return { past: [], future: [] };
}

export function cloneBlueprintGraph(graph: BlueprintGraph): BlueprintGraph {
  return structuredClone(graph);
}

/** Push a pre-change snapshot; clears redo, capped at 50 snapshots. */
export function pushBlueprintSnapshot<T>(
  history: BlueprintHistoryState<T>,
  snapshot: T,
): BlueprintHistoryState<T> {
  const past = [...history.past, structuredClone(snapshot)].slice(
    -BLUEPRINT_HISTORY_LIMIT,
  );
  return { past, future: [] };
}

/**
 * Pop the newest past snapshot as the new current graph, pushing the
 * outgoing graph onto the redo stack. No-op (same history reference)
 * when there is nothing to undo.
 */
export function undoBlueprintSnapshot<T>(
  history: BlueprintHistoryState<T>,
  currentGraph: T,
): { history: BlueprintHistoryState<T>; graph: T } {
  if (history.past.length === 0) return { history, graph: currentGraph };
  const previous = history.past[history.past.length - 1] as T;
  const nextHistory: BlueprintHistoryState<T> = {
    past: history.past.slice(0, -1),
    future: [structuredClone(currentGraph), ...history.future].slice(
      0,
      BLUEPRINT_HISTORY_LIMIT,
    ),
  };
  return { history: nextHistory, graph: structuredClone(previous) };
}

/** Mirror of undoBlueprintSnapshot for the redo stack. */
export function redoBlueprintSnapshot<T>(
  history: BlueprintHistoryState<T>,
  currentGraph: T,
): { history: BlueprintHistoryState<T>; graph: T } {
  if (history.future.length === 0) return { history, graph: currentGraph };
  const next = history.future[0] as T;
  const nextHistory: BlueprintHistoryState<T> = {
    past: [...history.past, structuredClone(currentGraph)].slice(
      -BLUEPRINT_HISTORY_LIMIT,
    ),
    future: history.future.slice(1),
  };
  return { history: nextHistory, graph: structuredClone(next) };
}

export interface BlueprintCommentGroup {
  id: string;
  label: string;
  nodeIds: string[];
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
}

/** All editor mutations use one chronological stack. Frame-only edits deliberately
 * omit the graph so undo/redo never publishes unchanged geometry. */
export interface BlueprintEditorSnapshot {
  graph: BlueprintGraph | null;
  groups: BlueprintCommentGroup[];
}
export type BlueprintEditorHistory = BlueprintHistoryState<BlueprintEditorSnapshot>;
export const createBlueprintEditorHistory = () => createBlueprintHistory<BlueprintEditorSnapshot>();
export function pushEditorSnapshot(history: BlueprintEditorHistory, graph: BlueprintGraph,
  groups: BlueprintCommentGroup[], kind: "graph" | "groups"): BlueprintEditorHistory {
  return pushBlueprintSnapshot(history, { graph: kind === "graph" ? graph : null, groups });
}
export function stepEditorHistory(history: BlueprintEditorHistory, graph: BlueprintGraph, groups: BlueprintCommentGroup[], direction: "undo" | "redo") {
  const entry = direction === "undo" ? history.past[history.past.length - 1] : history.future[0];
  const current: BlueprintEditorSnapshot = {graph: entry?.graph ? graph : null, groups};
  const result = direction === "undo" ? undoBlueprintSnapshot(history, current) : redoBlueprintSnapshot(history, current);
  return {history: result.history, state: result.graph};
}

/** Remove deleted members from each affected frame, preserve all unrelated metadata. */
export function removeDeletedGroupMembers(groups: BlueprintCommentGroup[], deleted: ReadonlySet<string>): BlueprintCommentGroup[] {
  let changed = false;
  const next = groups.flatMap(group => {
    const nodeIds = group.nodeIds.filter(id => !deleted.has(id));
    if (nodeIds.length === group.nodeIds.length) return [group];
    changed = true;
    return nodeIds.length ? [{...group, nodeIds}] : [];
  });
  return changed ? next : groups;
}
