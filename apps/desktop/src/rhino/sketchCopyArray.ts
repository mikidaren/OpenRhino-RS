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

export function parseSketchCopyArrayInput(raw: unknown): SketchCopyArrayParse {
  if (typeof raw !== "string") return null;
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
  record: unknown,
  spec: unknown,
): (Pt | PolarTransform)[] {
  const offsets: (Pt | PolarTransform)[] = [];
  if (!record || typeof record !== "object" || !spec || typeof spec !== "object") return [];
  const r = record as Record<string, unknown>;
  const s = spec as Record<string, unknown>;
  const count = s.count;
  if (typeof count !== "number" || !Number.isSafeInteger(count) || count < 1 || count > MAX_COPY_ARRAY_COUNT) return [];
  const mode = s.mode === "divide" ? "divide" : s.mode === "multiply" ? "multiply" : null;
  if (!mode) return [];
  const isArr3 = (v: unknown): v is Pt => Array.isArray(v) && v.length === 3 && v.every(Number.isFinite);

  if (r.kind === "move") {
    const t = r.translate;
    if (!isArr3(t) || (t as Pt).every((v) => v === 0)) return [];
    const tt = t as Pt;
    for (let k = 1; k <= count; k += 1) {
      const scale = mode === "multiply" ? k : k / count;
      offsets.push([tt[0] * scale, tt[1] * scale, tt[2] * scale]);
    }
    return offsets;
  }
  if (r.kind === "scale") {
    const pivot = r.pivot;
    const baseFactor = r.scaleFactor;
    if (!isArr3(pivot) || typeof baseFactor !== "number" || !Number.isFinite(baseFactor) || baseFactor <= 0 || baseFactor === 1) {
      return [];
    }
    const pp = pivot as Pt;
    for (let k = 1; k <= count; k += 1) {
      const f = mode === "multiply" ? Math.pow(baseFactor, k) : Math.pow(baseFactor, k / count);
      if (!Number.isFinite(f) || f <= 0) return [];
      offsets.push({ pivot: pp, scaleMatrix: [f, 0, 0, 0, f, 0, 0, 0, f] });
    }
    return offsets;
  }
  if (r.kind !== "rotate") return [];
  const pivot = r.pivot;
  const totalDeg = r.rotateDegZ;
  if (!isArr3(pivot) || typeof totalDeg !== "number" || !Number.isFinite(totalDeg) || totalDeg === 0) {
    return [];
  }
  const pp = pivot as Pt;
  const axis = r.rotateAxis;
  const hasAxis = axis !== undefined;
  if (hasAxis && !isArr3(axis)) return [];
  for (let k = 1; k <= count; k += 1) {
    const scale = mode === "multiply" ? k : k / count;
    const deg = totalDeg * scale;
    offsets.push(
      hasAxis
        ? { pivot: pp, scaleMatrix: polarMatrix(axis as Pt, deg) }
        : { pivot: pp, rotateDeg: [0, 0, deg] },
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
  if (!record || typeof record !== "object" || !spec || typeof spec !== "object" || !scene || typeof scene !== "object") {
    return { ok: false as const, error: "Invalid copy array input." };
  }
  const r = record as Record<string, unknown>;
  const sp = spec as Record<string, unknown>;
  const sc = scene as Record<string, unknown>;

  const mode = sp.mode === "multiply" || sp.mode === "divide" ? sp.mode : null;
  const count = sp.count;
  if (!mode || typeof count !== "number" || !Number.isSafeInteger(count) || count < 1) {
    return { ok: false as const, error: "Invalid copy array spec." };
  }

  const asArray = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
  const spawnedMeshIdsRaw = asArray(r.spawnedMeshIds).filter((x): x is string => typeof x === "string");
  const spawnedCurveIdsRaw = asArray(r.spawnedCurveIds).filter((x): x is string => typeof x === "string");
  const spawnedMeshSet = new Set(spawnedMeshIdsRaw);
  const spawnedCurveSet = new Set(spawnedCurveIdsRaw);

  const sceneMeshes = asArray(sc.sceneMeshes) as TriMeshData[];
  const sceneCurves = asArray(sc.sceneCurves) as CurveData[];
  const baseMeshes = sceneMeshes.filter((m) => m && typeof m === "object" && !spawnedMeshSet.has((m as { id?: unknown }).id as string));
  const baseCurves = sceneCurves.filter((c) => !c || typeof c !== "object" || !c.id || !spawnedCurveSet.has(c.id));

  let baseCages: Map<string, SubDCage>;
  try {
    baseCages = new Map([...(sc.subdCages instanceof Map ? sc.subdCages : new Map())].filter(([id]) => !spawnedMeshSet.has(id)));
  } catch {
    baseCages = new Map();
  }
  const baseProps = Object.create(null) as Record<string, ArchObjectProps>;
  const archPropsMap = (sc.archPropsMap && typeof sc.archPropsMap === "object" ? sc.archPropsMap : {}) as Record<string, ArchObjectProps>;
  for (const [key, val] of Object.entries(archPropsMap)) {
    if (spawnedMeshSet.has(key)) continue;
    // skip dangerous keys defensively
    if (key === "__proto__" || key === "constructor" || key === "toString") continue;
    baseProps[key] = val;
  }
  const blockInstances = asArray(sc.blockInstances) as BlockInstance[];
  const baseBlocks = blockInstances.filter(
    (b) => b && typeof b === "object" && !b.objectIds?.some((id) => spawnedMeshSet.has(id) || spawnedCurveSet.has(id)),
  );

  const sourceIds = asArray(r.sourceIds).filter((x): x is string => typeof x === "string");
  const sourceSet = new Set(sourceIds);
  const lockedMeshes = new Set(asArray(sc.lockedMeshIds).filter((x): x is string => typeof x === "string"));
  const hiddenMeshes = new Set(asArray(sc.hiddenMeshIds).filter((x): x is string => typeof x === "string"));
  const lockedCurves = new Set(asArray(sc.lockedCurveIds).filter((x): x is string => typeof x === "string"));
  const hiddenCurves = new Set(asArray(sc.hiddenCurveIds).filter((x): x is string => typeof x === "string"));

  const sourceMeshes = baseMeshes.filter(
    (m) => sourceSet.has(m.id) && !lockedMeshes.has(m.id) && !hiddenMeshes.has(m.id),
  );
  const sourceCurves = baseCurves.filter(
    (c) => !!c?.id && sourceSet.has(c.id) && !lockedCurves.has(c.id) && !hiddenCurves.has(c.id),
  );
  if (!sourceMeshes.length && !sourceCurves.length) {
    return { ok: false as const, error: "Original copy source objects are no longer available." };
  }

  const offsets = buildSketchCopyArrayOffsets(r, sp);
  if (!offsets.length) {
    return { ok: false as const, error: "Cannot build copy array from a zero transform." };
  }

  const existing = new Set<string>([
    ...baseMeshes.map((m) => m.id),
    ...baseCurves.flatMap((c) => (c?.id ? [c.id] : [])),
  ]);
  const baseGroupsRaw = Array.isArray(sc.groups) ? (sc.groups as ObjectGroup[]) : undefined;
  const baseGroups = baseGroupsRaw
    ?.map((g) => ({ ...g, ids: (Array.isArray(g.ids) ? g.ids : []).filter((id) => !spawnedMeshSet.has(id) && !spawnedCurveSet.has(id)) }))
    .filter((g) => g.ids.length > 0 || g.name === sc.activeEditGroupName);
  const staged = stageArrayOffsets(offsets, sourceMeshes, sourceCurves, baseCages, baseProps as Record<string, ArchObjectProps>, existing, baseGroups, typeof sc.activeEditGroupName === "string" ? sc.activeEditGroupName : undefined);
  if (!staged || !staged.ok) return (staged as { ok: false; error: string }) ?? { ok: false as const, error: "Staging failed." };

  const spawnedMeshIds = staged.addedMeshes.map((m) => m.id);
  const spawnedCurveIds = staged.addedCurves.flatMap((c) => (c.id ? [c.id] : []));
  return {
    ok: true as const,
    count,
    mode: mode as SketchCopyArrayMode,
    spawnedMeshIds,
    spawnedCurveIds,
    patch: {
      sceneMeshes: [...baseMeshes, ...staged.addedMeshes],
      sceneCurves: [...baseCurves, ...staged.addedCurves],
      subdCages: staged.subdCages,
      archPropsMap: staged.archPropsMap,
      ...(staged.groups ? { groups: staged.groups } : {}),
      ...(baseBlocks.length !== blockInstances.length ? { blockInstances: baseBlocks } : {}),
      selectedMeshIds: spawnedMeshIds,
      selectedCurveIds: spawnedCurveIds,
    },
  };
}
