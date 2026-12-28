import { bindBlockInstanceSlots } from "./blockInstanceAliases";
import type { BlockInstance, ObjectGroup } from "./appHelpers";

/**
 * Compute a unique group name preserving Rhino's `Group NN` numbering or
 * appending `(Copy)` / `(Copy N)` for custom names.
 */
function nextClonedGroupName(sourceName: string, existing: readonly ObjectGroup[]): string {
  const exists = (name: string) => {
    const folded = name.toLowerCase();
    return existing.some((g) => g.name.toLowerCase() === folded);
  };
  if (/^Group \d+$/i.test(sourceName)) {
    let n = 1;
    while (exists(`Group ${String(n).padStart(2, "0")}`)) n += 1;
    return `Group ${String(n).padStart(2, "0")}`;
  }
  const first = `${sourceName} (Copy)`;
  if (!exists(first)) return first;
  let n = 2;
  while (exists(`${sourceName} (Copy ${n})`)) n += 1;
  return `${sourceName} (Copy ${n})`;
}

/**
 * Clone complete groups whose members are all present in `idMap` (`oldId -> newId`).
 * When `activeEditGroupName` is set (copying inside an open group edit context),
 * newly copied objects are added to that active group, while strictly smaller
 * complete sub-groups are also cloned.
 *
 * Returns the updated `ObjectGroup[]` if anything changed, or `undefined`.
 */
export function cloneCopiedGroups(
  groups: readonly ObjectGroup[],
  idMap: ReadonlyMap<string, string>,
  activeEditGroupName?: string,
): ObjectGroup[] | undefined {
  if (!idMap.size) return undefined;
  let next: ObjectGroup[] | undefined;
  const ensure = () => (next ??= groups.map((g) => ({ ...g, ids: [...g.ids] })));

  if (activeEditGroupName) {
    const targetIdx = groups.findIndex((g) => g.name === activeEditGroupName);
    if (targetIdx >= 0) {
      const updated = ensure();
      const target = updated[targetIdx]!;
      const merged = new Set(target.ids);
      for (const newId of idMap.values()) merged.add(newId);
      target.ids = [...merged];
    }
  }

  for (const g of groups) {
    if (!g.ids.length || g.name === activeEditGroupName) continue;
    if (!g.ids.every((id) => idMap.has(id))) continue;
    const updated = ensure();
    updated.push({
      name: nextClonedGroupName(g.name, updated),
      ids: g.ids.map((id) => idMap.get(id)!),
    });
  }

  return next;
}

/**
 * Clone complete groups for each station produced by Array / ArrayLinear / ArrayPolar / xN / /N.
 * Each station supplies its ordered copied IDs matching `sourceMeshIds` and `sourceCurveIds`.
 */
export function cloneCopiedGroupsForStations(
  groups: readonly ObjectGroup[],
  sourceMeshIds: readonly string[],
  sourceCurveIds: readonly string[],
  stationMeshIds: readonly string[],
  stationCurveIds: readonly string[],
  activeEditGroupName?: string,
): ObjectGroup[] | undefined {
  const mCount = sourceMeshIds.length;
  const cCount = sourceCurveIds.length;
  const stations = Math.max(
    mCount ? Math.floor(stationMeshIds.length / mCount) : 0,
    cCount ? Math.floor(stationCurveIds.length / cCount) : 0,
  );
  if (stations <= 0) return undefined;
  let current: readonly ObjectGroup[] = groups;
  let changed = false;
  for (let s = 0; s < stations; s++) {
    const idMap = new Map<string, string>();
    for (let i = 0; i < mCount; i++) {
      const from = sourceMeshIds[i];
      const to = stationMeshIds[s * mCount + i];
      if (from && to) idMap.set(from, to);
    }
    for (let i = 0; i < cCount; i++) {
      const from = sourceCurveIds[i];
      const to = stationCurveIds[s * cCount + i];
      if (from && to) idMap.set(from, to);
    }
    const updated = cloneCopiedGroups(current, idMap, activeEditGroupName);
    if (updated) {
      current = updated;
      changed = true;
    }
  }
  return changed ? (current as ObjectGroup[]) : undefined;
}

/**
 * Clone complete block instances whose members are all present in `idMap` (`oldId -> newId`).
 * Used by non-translation copies (`Scale1D Copy=Yes`, `Rotate/Scale/Mirror Copy=Yes`).
 */
export function cloneCopiedBlockInstances(
  instances: readonly BlockInstance[],
  idMap: ReadonlyMap<string, string>,
  mapPoint: (p: [number, number, number]) => [number, number, number],
  newBlockId: () => string,
  scaleFactor = 1,
  angleDeltaDeg = 0,
): BlockInstance[] | undefined {
  if (!idMap.size || !instances.length) return undefined;
  const scale = Number.isFinite(scaleFactor) && Math.abs(scaleFactor) > 1e-9 ? scaleFactor : 1;
  const added: BlockInstance[] = [];
  for (const inst of instances) {
    if (!inst.objectIds.length || !inst.objectIds.every((id) => idMap.has(id))) continue;
    const ids = inst.objectIds.map((id) => idMap.get(id)!);
    added.push(
      bindBlockInstanceSlots(
        {
          ...inst,
          insertion: mapPoint(inst.insertion),
          scale: inst.scale * scale,
          angleDeg: inst.angleDeg + angleDeltaDeg,
        },
        newBlockId(),
        ids,
      ),
    );
  }
  return added.length ? [...instances, ...added] : undefined;
}
