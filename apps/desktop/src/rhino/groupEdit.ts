/**
 * Group / Block single-click expansion and double-click edit mode
 * (Wave Q-22B) — pure helpers shared by App and Viewport3D.
 *
 * Rhino behaviour being modelled:
 *  - Outside edit mode, clicking any member of a group (or any object in
 *    a block instance) selects the whole group / instance.
 *  - Double-clicking a grouped / blocked member enters "edit" mode for
 *    that group or instance: everything else is dimmed, and clicks then
 *    pick individual sub-objects inside the edit context only.
 *  - Double-clicking empty space (or anywhere outside the current edit
 *    context), or pressing Esc, exits edit mode.
 *  - While a block instance is being edited, transforming one of its
 *    members propagates the same delta to the matching members of every
 *    sibling instance of the same block, so all copies stay in sync.
 *
 * The group / block-instance shapes accepted here are intentionally
 * loose: App stores groups as `{ name, ids }` and block instances as
 * `{ id, blockName, objectIds }`, while the edit-context vocabulary uses
 * `memberIds` / `instanceId`. Both spellings are honoured.
 */

export interface GroupLike {
  name: string;
  memberIds?: string[];
  ids?: string[];
}

export interface BlockInstanceLike {
  instanceId?: string;
  id?: string;
  blockName: string;
  memberIds?: string[];
  objectIds?: string[];
}

/** Active group/block edit context, or `null` when not editing. */
export type GroupEditContext =
  | { kind: "group"; name: string; memberIds: string[] }
  | { kind: "block"; instanceId: string; blockName: string; memberIds: string[] }
  | null;

export type Vec3Tuple = [number, number, number];

/** Transform applied to positions/points by `syncBlockSiblingsDelta`. */
export interface TransformDeltaLike {
  translate?: Vec3Tuple;
  /** Euler rotation in degrees, applied X then Y then Z about `pivot`. */
  rotateDeg?: Vec3Tuple;
  /** Per-axis scale about `pivot`. */
  scale?: Vec3Tuple;
  pivot?: Vec3Tuple;
}

/** Member ids of a group, whichever spelling the caller stored. */
export function groupMemberIds(group: GroupLike): string[] {
  return dedupeStrings([...(group.memberIds ?? []), ...(group.ids ?? [])]);
}

/** Member ids of a block instance, whichever spelling the caller stored. */
export function blockInstanceMemberIds(instance: BlockInstanceLike): string[] {
  return dedupeStrings([...(instance.memberIds ?? []), ...(instance.objectIds ?? [])]);
}

/** Instance id of a block instance, whichever spelling the caller stored. */
export function blockInstanceId(instance: BlockInstanceLike): string {
  return instance.instanceId ?? instance.id ?? "";
}

function dedupeStrings(values: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const value of values) {
    if (typeof value !== "string" || value.length === 0) continue;
    if (seen.has(value)) continue;
    seen.add(value);
    out.push(value);
  }
  return out;
}

/**
 * Expand a click selection to whole groups / block instances.
 *
 * `editCtx === null`: clicking ANY member expands to ALL members of its
 * group and of its block instance. `editCtx` active: the click is
 * restricted to `editCtx.memberIds` with NO expansion, so individual
 * sub-objects inside the edited group/block can be moved on their own.
 */
export function expandSelectionForGroupsAndBlocks(
  clickedIds: readonly string[],
  groups: readonly GroupLike[],
  blockInstances: readonly BlockInstanceLike[],
  editCtx: GroupEditContext,
): string[] {
  const clicked = dedupeStrings(clickedIds);
  if (editCtx) {
    const allowed = new Set(editCtx.memberIds);
    return clicked.filter((id) => allowed.has(id));
  }
  const result = [...clicked];
  const present = new Set(result);
  const addAll = (ids: readonly string[]) => {
    for (const id of ids) {
      if (!present.has(id)) {
        present.add(id);
        result.push(id);
      }
    }
  };
  for (const id of clicked) {
    for (const group of groups) {
      const members = groupMemberIds(group);
      if (members.includes(id)) addAll(members);
    }
    for (const instance of blockInstances) {
      const members = blockInstanceMemberIds(instance);
      if (members.includes(id)) addAll(members);
    }
  }
  return result;
}

/**
 * Resolve a viewport double-click to the edit context to activate.
 *
 * Double-clicking a group/block member enters edit mode for that
 * group/instance; double-clicking empty space (`hitId === null`) or
 * anywhere outside the current edit context exits edit mode (`null`).
 * Double-clicking a member of the already-active context keeps it.
 */
export function resolveDoubleClickTarget(
  hitId: string | null,
  groups: readonly GroupLike[],
  blockInstances: readonly BlockInstanceLike[],
  currentEdit: GroupEditContext,
): GroupEditContext {
  if (hitId === null) return null;
  if (currentEdit && !currentEdit.memberIds.includes(hitId)) return null;

  const group = groups.find((g) => groupMemberIds(g).includes(hitId));
  if (group) {
    return { kind: "group", name: group.name, memberIds: groupMemberIds(group) };
  }
  const instance = blockInstances.find((i) => blockInstanceMemberIds(i).includes(hitId));
  if (instance) {
    return {
      kind: "block",
      instanceId: blockInstanceId(instance),
      blockName: instance.blockName,
      memberIds: blockInstanceMemberIds(instance),
    };
  }
  // Inside the active context but not a grouped/blocked member: stay.
  return currentEdit ?? null;
}

/**
 * Ids to render dimmed while editing: every mesh not in the edit
 * context. Returns `[]` when not editing (nothing is dimmed).
 */
export function computeDimmedIdsForEditMode(
  allMeshIds: readonly string[],
  editCtx: GroupEditContext,
): string[] {
  if (!editCtx) return [];
  const members = new Set(editCtx.memberIds);
  return dedupeStrings(allMeshIds).filter((id) => !members.has(id));
}

/** Human-readable label for the edit-mode pill, e.g. a group/block name. */
export function labelForEditContext(editCtx: GroupEditContext): string | null {
  if (!editCtx) return null;
  return editCtx.kind === "group" ? editCtx.name : editCtx.blockName;
}

function rotatePoint(point: Vec3Tuple, pivot: Vec3Tuple, rotateDeg: Vec3Tuple): Vec3Tuple {
  let [x, y, z] = [point[0] - pivot[0], point[1] - pivot[1], point[2] - pivot[2]];
  const [rx, ry, rz] = rotateDeg;
  if (rx) {
    const rad = (rx * Math.PI) / 180;
    const c = Math.cos(rad);
    const s = Math.sin(rad);
    [y, z] = [y * c - z * s, y * s + z * c];
  }
  if (ry) {
    const rad = (ry * Math.PI) / 180;
    const c = Math.cos(rad);
    const s = Math.sin(rad);
    [x, z] = [x * c + z * s, -x * s + z * c];
  }
  if (rz) {
    const rad = (rz * Math.PI) / 180;
    const c = Math.cos(rad);
    const s = Math.sin(rad);
    [x, y] = [x * c - y * s, x * s + y * c];
  }
  return [x + pivot[0], y + pivot[1], z + pivot[2]];
}

function applyDeltaToPoint(point: readonly number[], delta: TransformDeltaLike): Vec3Tuple {
  const pivot: Vec3Tuple = delta.pivot ?? [0, 0, 0];
  let p: Vec3Tuple = [point[0] ?? 0, point[1] ?? 0, point[2] ?? 0];
  if (delta.scale) {
    p = [
      pivot[0] + (p[0] - pivot[0]) * delta.scale[0],
      pivot[1] + (p[1] - pivot[1]) * delta.scale[1],
      pivot[2] + (p[2] - pivot[2]) * delta.scale[2],
    ];
  }
  if (delta.rotateDeg && (delta.rotateDeg[0] || delta.rotateDeg[1] || delta.rotateDeg[2])) {
    p = rotatePoint(p, pivot, delta.rotateDeg);
  }
  if (delta.translate) {
    p = [p[0] + delta.translate[0], p[1] + delta.translate[1], p[2] + delta.translate[2]];
  }
  return p;
}

/**
 * Propagate a transform made inside Block edit mode to sibling
 * instances of the same block.
 *
 * Returns a NEW array in which every mesh/curve belonging to another
 * instance of `editCtx.blockName` has `delta` applied to its
 * `positions` (meshes) or `points` (curves); objects in the edited
 * instance (and everywhere else) are returned unchanged. When not in
 * block edit mode this is a no-op returning a shallow copy.
 */
export function syncBlockSiblingsDelta<T extends { id?: string }>(
  meshes: readonly T[],
  blockInstances: readonly BlockInstanceLike[],
  editCtx: GroupEditContext,
  delta: TransformDeltaLike,
): T[] {
  const copy = [...meshes];
  if (!editCtx || editCtx.kind !== "block") return copy;

  const editedMembers = new Set(editCtx.memberIds);
  const siblingIds = new Set<string>();
  for (const instance of blockInstances) {
    if (instance.blockName !== editCtx.blockName) continue;
    if (blockInstanceId(instance) === editCtx.instanceId) continue;
    for (const id of blockInstanceMemberIds(instance)) {
      if (!editedMembers.has(id)) siblingIds.add(id);
    }
  }
  if (siblingIds.size === 0) return copy;

  return copy.map((entry) => {
    if (!entry.id || !siblingIds.has(entry.id)) return entry;
    const record = entry as unknown as Record<string, unknown>;
    const next: Record<string, unknown> = { ...record };
    let touched = false;
    for (const key of ["positions", "points"] as const) {
      const points = record[key];
      if (Array.isArray(points)) {
        next[key] = points.map((point) =>
          Array.isArray(point) ? applyDeltaToPoint(point, delta) : point,
        );
        touched = true;
      }
    }
    return touched ? (next as T) : entry;
  });
}
