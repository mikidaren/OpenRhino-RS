import { stageArrayOffsets } from "../app/legacyArray";
import type { BlockInstance, ObjectGroup } from "../app/appHelpers";
import type { Pt } from "../core/geometry/math";
import type { SubDCage } from "../core/geometry/subd";
import type { ArchObjectProps, CurveData, TriMeshData } from "../types/blueprint";
import { polarMatrix } from "./polarAxis";
import type { PolarTransform } from "./polarCopies";

export type SketchCopyArrayMode = "multiply" | "divide";
export type SketchCopyArraySpec = { mode: SketchCopyArrayMode; count: number };
export type SketchCopyArrayParse = SketchCopyArraySpec | { error: string } | null;

export type SketchCopyTransformRecord = {
  documentSession: object;
  revision: number;
  sourceIds: readonly string[];
  spawnedMeshIds: readonly string[];
  spawnedCurveIds: readonly string[];
  kind: "move" | "rotate" | "scale";
  translate?: Pt;
  pivot?: Pt;
  rotateDegZ?: number;
  rotateAxis?: Pt;
  scaleFactor?: number;
};

const MAX_COPY_ARRAY_COUNT = 200;

export function parseSketchCopyArrayInput(raw: string): SketchCopyArrayParse {
  const text = raw.trim();
  const mul = /^(?:[x*]\s*(\d+)|(\d+)\s*[x*])$/i.exec(text);
  const div = mul ? null : /^(?:\/\s*(\d+)|(\d+)\s*\/)$/i.exec(text);
  const match = mul ?? div;
  if (!match) return null;
  const count = Number(match[1] ?? match[2]);
  if (!Number.isSafeInteger(count) || count < 1 || count > MAX_COPY_ARRAY_COUNT) {
    return { error: `Copy array count must be an integer between 1 and ${MAX_COPY_ARRAY_COUNT}.` };
  }
  return { mode: mul ? "multiply" : "divide", count };
}

export function buildSketchCopyArrayOffsets(
  record: SketchCopyTransformRecord,
  spec: SketchCopyArraySpec,
): (Pt | PolarTransform)[] {
  const offsets: (Pt | PolarTransform)[] = [];
  if (record.kind === "move") {
    const t = record.translate;
    if (!t || !t.every(Number.isFinite) || t.every((v) => v === 0)) return [];
    for (let k = 1; k <= spec.count; k += 1) {
      const scale = spec.mode === "multiply" ? k : k / spec.count;
      offsets.push([t[0] * scale, t[1] * scale, t[2] * scale]);
    }
    return offsets;
  }
  if (record.kind === "scale") {
    const pivot = record.pivot;
    const baseFactor = record.scaleFactor;
    if (!pivot || !pivot.every(Number.isFinite) || baseFactor === undefined || !Number.isFinite(baseFactor) || baseFactor <= 0 || baseFactor === 1) {
      return [];
    }
    for (let k = 1; k <= spec.count; k += 1) {
      const f = spec.mode === "multiply" ? Math.pow(baseFactor, k) : Math.pow(baseFactor, k / spec.count);
      if (!Number.isFinite(f) || f <= 0) return [];
      offsets.push({ pivot, scaleMatrix: [f, 0, 0, 0, f, 0, 0, 0, f] });
    }
    return offsets;
  }
  const pivot = record.pivot;
  const totalDeg = record.rotateDegZ;
  if (!pivot || !pivot.every(Number.isFinite) || totalDeg === undefined || !Number.isFinite(totalDeg) || totalDeg === 0) {
    return [];
  }
  for (let k = 1; k <= spec.count; k += 1) {
    const scale = spec.mode === "multiply" ? k : k / spec.count;
    const deg = totalDeg * scale;
    offsets.push(
      record.rotateAxis
        ? { pivot, scaleMatrix: polarMatrix(record.rotateAxis, deg) }
        : { pivot, rotateDeg: [0, 0, deg] },
    );
  }
  return offsets;
}

export function stageSketchCopyArray(
  record: SketchCopyTransformRecord,
  spec: SketchCopyArraySpec,
  scene: {
    sceneMeshes: readonly TriMeshData[];
    sceneCurves: readonly CurveData[];
    subdCages: ReadonlyMap<string, SubDCage>;
    archPropsMap: Record<string, ArchObjectProps>;
    blockInstances: readonly BlockInstance[];
    groups?: readonly ObjectGroup[];
    activeEditGroupName?: string;
    lockedMeshIds: readonly string[];
    hiddenMeshIds: readonly string[];
    lockedCurveIds: readonly string[];
    hiddenCurveIds: readonly string[];
  },
) {
  const spawnedMeshSet = new Set(record.spawnedMeshIds);
  const spawnedCurveSet = new Set(record.spawnedCurveIds);
  const baseMeshes = scene.sceneMeshes.filter((m) => !spawnedMeshSet.has(m.id));
  const baseCurves = scene.sceneCurves.filter((c) => !c.id || !spawnedCurveSet.has(c.id));
  const baseCages = new Map([...scene.subdCages].filter(([id]) => !spawnedMeshSet.has(id)));
  const baseProps: Record<string, ArchObjectProps> = {};
  for (const [key, val] of Object.entries(scene.archPropsMap)) {
    if (!spawnedMeshSet.has(key)) baseProps[key] = val;
  }
  const baseBlocks = scene.blockInstances.filter(
    (b) => !b.objectIds.some((id) => spawnedMeshSet.has(id) || spawnedCurveSet.has(id)),
  );

  const sourceSet = new Set(record.sourceIds);
  const lockedMeshes = new Set(scene.lockedMeshIds);
  const hiddenMeshes = new Set(scene.hiddenMeshIds);
  const lockedCurves = new Set(scene.lockedCurveIds);
  const hiddenCurves = new Set(scene.hiddenCurveIds);

  const sourceMeshes = baseMeshes.filter(
    (m) => sourceSet.has(m.id) && !lockedMeshes.has(m.id) && !hiddenMeshes.has(m.id),
  );
  const sourceCurves = baseCurves.filter(
    (c) => !!c.id && sourceSet.has(c.id) && !lockedCurves.has(c.id) && !hiddenCurves.has(c.id),
  );
  if (!sourceMeshes.length && !sourceCurves.length) {
    return { ok: false as const, error: "Original copy source objects are no longer available." };
  }

  const offsets = buildSketchCopyArrayOffsets(record, spec);
  if (!offsets.length) {
    return { ok: false as const, error: "Cannot build copy array from a zero transform." };
  }

  const existing = new Set([
    ...baseMeshes.map((m) => m.id),
    ...baseCurves.flatMap((c) => (c.id ? [c.id] : [])),
  ]);
  const baseGroups = scene.groups
    ?.map((g) => ({ ...g, ids: g.ids.filter((id) => !spawnedMeshSet.has(id) && !spawnedCurveSet.has(id)) }))
    .filter((g) => g.ids.length > 0 || g.name === scene.activeEditGroupName);
  const staged = stageArrayOffsets(offsets, sourceMeshes, sourceCurves, baseCages, baseProps, existing, baseGroups, scene.activeEditGroupName);
  if (!staged.ok) return staged;

  const spawnedMeshIds = staged.addedMeshes.map((m) => m.id);
  const spawnedCurveIds = staged.addedCurves.flatMap((c) => (c.id ? [c.id] : []));
  return {
    ok: true as const,
    count: spec.count,
    mode: spec.mode,
    spawnedMeshIds,
    spawnedCurveIds,
    patch: {
      sceneMeshes: [...baseMeshes, ...staged.addedMeshes],
      sceneCurves: [...baseCurves, ...staged.addedCurves],
      subdCages: staged.subdCages,
      archPropsMap: staged.archPropsMap,
      ...(staged.groups ? { groups: staged.groups } : {}),
      ...(baseBlocks.length !== scene.blockInstances.length ? { blockInstances: baseBlocks } : {}),
      selectedMeshIds: spawnedMeshIds,
      selectedCurveIds: spawnedCurveIds,
    },
  };
}
