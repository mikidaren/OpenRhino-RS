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
  /** World-space insertion point of the instance (defaults to the origin). */
  insertion?: Vec3Tuple;
  /** Uniform instance scale (defaults to 1). */
  scale?: number;
  /** Rotation about Z in degrees (defaults to 0). */
  angleDeg?: number;
}

/** Active group/block edit context, or `null` when not editing. */
export type GroupEditContext =
  | { kind: "group"; name: string; memberIds: string[]; parent?: GroupEditContext }
  | { kind: "block"; instanceId: string; blockName: string; memberIds: string[]; parent?: GroupEditContext }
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
export function groupMemberIds(group: GroupLike | null | undefined): string[] {
  if (!group || typeof group !== "object") return [];
  const memberIds = Array.isArray(group.memberIds) ? group.memberIds : [];
  const ids = Array.isArray(group.ids) ? group.ids : [];
  return dedupeStrings([...memberIds, ...ids]);
}

/** Member ids of a block instance, whichever spelling the caller stored. */
export function blockInstanceMemberIds(instance: BlockInstanceLike | null | undefined): string[] {
  if (!instance || typeof instance !== "object") return [];
  const memberIds = Array.isArray(instance.memberIds) ? instance.memberIds : [];
  const objectIds = Array.isArray(instance.objectIds) ? instance.objectIds : [];
  return dedupeStrings([...memberIds, ...objectIds]);
}

/** Instance id of a block instance, whichever spelling the caller stored. */
export function blockInstanceId(instance: BlockInstanceLike | null | undefined): string {
  if (!instance || typeof instance !== "object") return "";
  const instanceId = instance.instanceId;
  const id = instance.id;
  return (typeof instanceId === "string" && instanceId.length > 0 ? instanceId : (typeof id === "string" ? id : "")) || "";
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
 * Expand a click selection to whole groups / block instances, transitively
 * across mutually nested Group↔Block hierarchies.
 *
 * `editCtx === null`: clicking ANY member expands transitively to ALL members
 * of its outermost group(s) and block instance(s). `editCtx` active: clicks are
 * restricted to `editCtx.memberIds`, and expand only through strictly smaller
 * nested child groups / block instances inside `editCtx`.
 */
export function expandSelectionForGroupsAndBlocks(
  clickedIds: readonly string[] | null | undefined,
  groups: readonly GroupLike[] | null | undefined,
  blockInstances: readonly BlockInstanceLike[] | null | undefined,
  editCtx: GroupEditContext | null | undefined,
): string[] {
  const safeGroups = Array.isArray(groups) ? groups : [];
  const safeInstances = Array.isArray(blockInstances) ? blockInstances : [];
  const clicked = dedupeStrings(Array.isArray(clickedIds) ? clickedIds : []);
  const ctx = editCtx && typeof editCtx === "object" ? editCtx : null;
  if (ctx) {
    const allowedMembers = Array.isArray(ctx.memberIds) ? ctx.memberIds : [];
    const allowed = new Set(allowedMembers.filter((v) => typeof v === "string"));
    const result = clicked.filter((id) => allowed.has(id));
    const present = new Set(result);
    const isStrictChild = (members: readonly string[]) =>
      members.length > 0 &&
      members.length <= allowed.size &&
      members.every((id) => allowed.has(id)) &&
      !(members.length === allowed.size && ctx.kind === "group");
    const containers: string[][] = [
      ...safeGroups
        .filter((g) => !(ctx.kind === "group" && typeof g?.name === "string" && g.name === (ctx as { name?: string }).name))
        .map(groupMemberIds)
        .filter((m) => m.length > 0 && m.length < allowed.size && m.every((id) => allowed.has(id))),
      ...safeInstances
        .filter((b) => !(ctx.kind === "block" && blockInstanceId(b) === (ctx as { instanceId?: string }).instanceId))
        .map(blockInstanceMemberIds)
        .filter(isStrictChild),
    ];
    let changed = true;
    let guard = 0;
    while (changed && guard < allowed.size + 1) {
      changed = false;
      guard += 1;
      for (const members of containers) {
        if (!members.some((id) => present.has(id))) continue;
        for (const id of members) {
          if (!present.has(id)) {
            present.add(id);
            result.push(id);
            changed = true;
          }
        }
      }
    }
    return result;
  }
  const result = [...clicked];
  const present = new Set(result);
  const containers: string[][] = [
    ...safeGroups.map(groupMemberIds),
    ...safeInstances.map(blockInstanceMemberIds),
  ];
  let changed = true;
  let guard = 0;
  while (changed && guard < 10000) {
    changed = false;
    guard += 1;
    for (const members of containers) {
      if (!members.some((id) => present.has(id))) continue;
      for (const id of members) {
        if (!present.has(id)) {
          present.add(id);
          result.push(id);
          changed = true;
        }
      }
    }
  }
  return result;
}

/**
 * Resolve a viewport double-click to the edit context to activate.
 *
 * Outside edit mode, enters the outermost containing group/block.
 * Inside edit mode, double-clicking a nested child group/block drills down
 * one level (retaining `parent` for breadcrumb & Esc step-out);
 * double-clicking empty space (`hitId === null`) or outside exits edit mode.
 */
export function resolveDoubleClickTarget(
  hitId: string | null | undefined,
  groups: readonly GroupLike[] | null | undefined,
  blockInstances: readonly BlockInstanceLike[] | null | undefined,
  currentEdit: GroupEditContext | null | undefined,
): GroupEditContext {
  if (typeof hitId !== "string" || hitId.length === 0) return null;
  const safeGroups = Array.isArray(groups) ? groups : [];
  const safeInstances = Array.isArray(blockInstances) ? blockInstances : [];
  const ctx = currentEdit && typeof currentEdit === "object" ? currentEdit : null;
  if (ctx) {
    const members = Array.isArray(ctx.memberIds) ? ctx.memberIds : [];
    if (!members.includes(hitId)) return null;
  }

  type Candidate = { ctx: Exclude<GroupEditContext, null>; size: number; kindRank: number };
  const candidates: Candidate[] = [];
  for (const g of safeGroups) {
    if (!g) continue;
    const members = groupMemberIds(g);
    if (!members.includes(hitId)) continue;
    candidates.push({
      ctx: { kind: "group", name: g.name, memberIds: members },
      size: members.length,
      kindRank: 0, // groups wrap blocks at equal size
    });
  }
  for (const i of safeInstances) {
    if (!i) continue;
    const members = blockInstanceMemberIds(i);
    if (!members.includes(hitId)) continue;
    candidates.push({
      ctx: {
        kind: "block",
        instanceId: blockInstanceId(i),
        blockName: i.blockName,
        memberIds: members,
      },
      size: members.length,
      kindRank: 1,
    });
  }

  if (!ctx) {
    candidates.sort((a, b) => b.size - a.size || a.kindRank - b.kindRank);
    return candidates[0]?.ctx ?? null;
  }

  const allowed = new Set(Array.isArray(ctx.memberIds) ? ctx.memberIds : []);
  const sameContext = (c: Exclude<GroupEditContext, null>) =>
    c.kind === ctx.kind &&
    (c.kind === "group"
      ? c.name === (ctx as Extract<GroupEditContext, { kind: "group" }>).name
      : c.instanceId === (ctx as Extract<GroupEditContext, { kind: "block" }>).instanceId);

  const inner = candidates
    .filter(
      ({ ctx }) =>
        !sameContext(ctx) &&
        ctx.memberIds.length > 0 &&
        ctx.memberIds.length <= allowed.size &&
        ctx.memberIds.every((id) => allowed.has(id)),
    )
    .sort((a, b) => b.size - a.size || a.kindRank - b.kindRank);

  if (inner.length) {
    return { ...inner[0]!.ctx, parent: ctx };
  }
  // Inside the active context with no deeper nested container: stay.
  return ctx;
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

/** Human-readable breadcrumb label for the edit-mode pill. */
export function labelForEditContext(editCtx: GroupEditContext): string | null {
  if (!editCtx) return null;
  const parts: string[] = [];
  let cursor: GroupEditContext = editCtx;
  while (cursor) {
    parts.unshift(cursor.kind === "group" ? cursor.name : cursor.blockName);
    cursor = cursor.parent ?? null;
  }
  return parts.join(" › ");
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

/** Result of propagating an addition made inside a block edit. */
export interface BlockAdditionResult<TMesh extends { id: string }, TCurve extends { id?: string }> {
  addedMeshes: TMesh[];
  addedCurves: TCurve[];
  /** Map from sibling instanceId -> newly generated object IDs appended to that instance. */
  siblingNewIds: Record<string, string[]>;
}

function rotateXY(x: number, y: number, angleDeg: number): [number, number] {
  if (!angleDeg) return [x, y];
  const rad = (angleDeg * Math.PI) / 180;
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  return [x * c - y * s, x * s + y * c];
}

/**
 * Propagate objects added while editing one block instance to every
 * sibling instance of the same block.
 *
 * Each added object is cloned per sibling and mapped from the edited
 * instance's world space into the sibling's world space through block
 * local space: subtract the source insertion, rotate by -source angle,
 * divide by source scale, then multiply by the sibling scale, rotate by
 * the sibling angle, and add the sibling insertion.
 *
 * Returns the freshly generated meshes/curves plus the new ids per
 * sibling instance. Outside block edit mode (or with no siblings) the
 * result is empty.
 */
export function propagateBlockAddition<
  TMesh extends { id: string; name?: string; positions: Vec3Tuple[]; edges?: Vec3Tuple[] },
  TCurve extends { id?: string; name?: string; points: { x: number; y: number; z: number }[] },
>(
  addedMeshes: readonly TMesh[],
  addedCurves: readonly TCurve[],
  blockInstances: readonly BlockInstanceLike[],
  editCtx: GroupEditContext,
  makeId: (prefix: "mesh" | "crv") => string,
): BlockAdditionResult<TMesh, TCurve> {
  const empty: BlockAdditionResult<TMesh, TCurve> = { addedMeshes: [], addedCurves: [], siblingNewIds: {} };
  if (!editCtx || editCtx.kind !== "block") return empty;

  const sourceInst = blockInstances.find((i) => blockInstanceId(i) === editCtx.instanceId);
  const srcIns: Vec3Tuple = sourceInst?.insertion ?? [0, 0, 0];
  const srcScale = sourceInst?.scale ?? 1;
  const srcAngle = sourceInst?.angleDeg ?? 0;

  const addedMeshesOut: TMesh[] = [];
  const addedCurvesOut: TCurve[] = [];
  const siblingNewIds: Record<string, string[]> = {};

  for (const sib of blockInstances) {
    if (sib.blockName !== editCtx.blockName) continue;
    const sibId = blockInstanceId(sib);
    if (sibId === editCtx.instanceId) continue;
    const sibIns: Vec3Tuple = sib.insertion ?? [0, 0, 0];
    const sibScale = sib.scale ?? 1;
    const sibAngle = sib.angleDeg ?? 0;
    const scaleIn = Math.abs(srcScale) > 1e-12 ? srcScale : 1;

    const toSibling = (p: Vec3Tuple): Vec3Tuple => {
      // world -> source-instance space
      let x = p[0] - srcIns[0];
      let y = p[1] - srcIns[1];
      let z = p[2] - srcIns[2];
      [x, y] = rotateXY(x, y, -srcAngle);
      x /= scaleIn;
      y /= scaleIn;
      z /= scaleIn;
      // block-local -> sibling world
      x *= sibScale;
      y *= sibScale;
      z *= sibScale;
      [x, y] = rotateXY(x, y, sibAngle);
      return [x + sibIns[0], y + sibIns[1], z + sibIns[2]];
    };

    const ids: string[] = [];
    for (const mesh of addedMeshes) {
      const id = makeId("mesh");
      const cloned: TMesh = {
        ...mesh,
        id,
        positions: mesh.positions.map(toSibling),
        ...(mesh.edges ? { edges: mesh.edges.map(toSibling) } : {}),
      };
      addedMeshesOut.push(cloned);
      ids.push(id);
    }
    for (const curve of addedCurves) {
      const id = makeId("crv");
      const cloned: TCurve = {
        ...curve,
        id,
        points: curve.points.map((p) => {
          const q = toSibling([p.x, p.y, p.z]);
          return { x: q[0], y: q[1], z: q[2] };
        }),
      };
      addedCurvesOut.push(cloned);
      ids.push(id);
    }
    if (ids.length > 0) siblingNewIds[sibId] = ids;
  }

  return { addedMeshes: addedMeshesOut, addedCurves: addedCurvesOut, siblingNewIds };
}
