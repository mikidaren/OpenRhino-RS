import { readBrandPreference } from "../core/brandStorage";
import { WORLD_FRONT_CPLANE, WORLD_RIGHT_CPLANE, WORLD_TOP_CPLANE, isCPlaneState } from "../viewport/cplane";
import type { CPlaneState } from "../viewport/cplane";
import type { NamedViewBookmark } from "../components/NamedViewsPopover";
import type { ReferenceImage } from "../core/referenceImage";
import type { CurveData, TriMeshData } from "../types/blueprint";
import type { Pt } from "./types";

export const NAMED_VIEWS_STORAGE_KEY = "tomo3d.namedViews" + ".v1";

export interface ObjectGroup {
  name: string;
  ids: string[];
}

export interface BlockDef {
  name: string;
  basePoint: [number, number, number];
  meshes: TriMeshData[];
  curves: CurveData[];
}

export interface BlockInstance {
  id: string;
  blockName: string;
  insertion: [number, number, number];
  scale: number;
  angleDeg: number;
  objectIds: string[];
}

export const NAMED_CPLANES_STORAGE_KEY = "tomo3d.namedCPlanes." + "v1";

export function loadNamedCPlanes(): Record<string, CPlaneState> {
  try {
    const raw = readBrandPreference(window.localStorage, NAMED_CPLANES_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return {};
    const out: Record<string, CPlaneState> = {};
    for (const [key, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (isCPlaneState(value)) out[key] = value;
    }
    return out;
  } catch {
    return {};
  }
}

export function saveNamedCPlanes(map: Record<string, CPlaneState>): void {
  try {
    window.localStorage.setItem(NAMED_CPLANES_STORAGE_KEY, JSON.stringify(map));
  } catch {
    /* persistence is best-effort */
  }
}

/** Watertight check: every triangle edge is shared by exactly two triangles. */
export function meshIsClosed(m: TriMeshData): boolean {
  const count = new Map<string, number>();
  const tri = m.indices.length > 0 ? m.indices : m.positions.map((_, i) => i);
  for (let i = 0; i + 2 < tri.length; i += 3) {
    const ids = [tri[i] as number, tri[i + 1] as number, tri[i + 2] as number];
    for (let e = 0; e < 3; e += 1) {
      const a = ids[e] as number;
      const b = ids[(e + 1) % 3] as number;
      const key = a < b ? `${a}_${b}` : `${b}_${a}`;
      count.set(key, (count.get(key) ?? 0) + 1);
    }
  }
  if (count.size === 0) return false;
  for (const n of count.values()) if (n !== 2) return false;
  return true;
}

/** Geometry fingerprint used by SelDup. */
export function meshSignature(m: TriMeshData): string {
  const pts = m.positions
    .map((p) => `${p[0].toFixed(3)},${p[1].toFixed(3)},${p[2].toFixed(3)}`)
    .join(";");
  return `${pts}|${m.indices.length}`;
}

/** Axis-aligned bounds of a point soup (used by DimArea / DimVolume / Hatch). */
export function boundsOfPoints(points: [number, number, number][]): { min: Pt; max: Pt } | null {
  if (points.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of points) {
    for (let i = 0; i < 3; i += 1) {
      const value = p[i] as number;
      if (value < (min[i] as number)) min[i] = value;
      if (value > (max[i] as number)) max[i] = value;
    }
  }
  return { min, max };
}

/** Merge a list of meshes into one mesh (attributes concatenated, indices offset). */
export function mergeMeshList(meshes: TriMeshData[], name: string): TriMeshData | null {
  if (meshes.length === 0) return null;
  const first = meshes[0] as TriMeshData;
  const out: TriMeshData = {
    id: "",
    name,
    layer: first.layer,
    color: [...first.color] as [number, number, number],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };
  for (const m of meshes) {
    const base = out.positions.length;
    out.positions.push(...m.positions.map((p) => [...p] as [number, number, number]));
    out.normals.push(...m.normals.map((n) => [...n] as [number, number, number]));
    const idx = m.indices.length > 0 ? m.indices : m.positions.map((_, i) => i);
    out.indices.push(...idx.map((i) => i + base));
    out.edges.push(...m.edges.map((e) => [...e] as [number, number, number]));
  }
  return out;
}

export async function nativeMeshBoolean(
  op: "Union" | "Difference" | "Intersection",
  a: TriMeshData,
  b: TriMeshData,
): Promise<TriMeshData> {
  const { meshCsg } = await import("../core/geometry/meshCsg");
  return meshCsg(op, a, b);
}

export function isFiniteVec3(value: unknown): value is [number, number, number] {
  return (
    Array.isArray(value) &&
    value.length === 3 &&
    value.every((v) => typeof v === "number" && Number.isFinite(v))
  );
}

export function isNamedViewBookmark(value: unknown): value is NamedViewBookmark {
  if (!value || typeof value !== "object") return false;
  const v = value as Record<string, unknown>;
  return (
    typeof v["id"] === "string" &&
    v["id"].length > 0 &&
    typeof v["name"] === "string" &&
    isFiniteVec3(v["position"]) &&
    isFiniteVec3(v["target"]) &&
    typeof v["createdAt"] === "number" &&
    Number.isFinite(v["createdAt"])
  );
}

export function loadNamedViews(): NamedViewBookmark[] {
  try {
    const raw = readBrandPreference(window.localStorage, NAMED_VIEWS_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(isNamedViewBookmark);
  } catch {
    return [];
  }
}

export function makeCachedLoader<T>(factory: () => Promise<T>): () => Promise<T> {
  let cached: Promise<T> | null = null;
  return () => {
    cached ??= factory();
    return cached;
  };
}

export function cplaneForReference(image: ReferenceImage): CPlaneState {
  const base = image.plane === "top" ? WORLD_TOP_CPLANE : image.plane === "front" ? WORLD_FRONT_CPLANE : WORLD_RIGHT_CPLANE;
  const origin: Pt = image.plane === "top" ? [0, 0, image.origin.z]
    : image.plane === "front" ? [0, image.origin.y, 0] : [image.origin.x, 0, 0];
  return { ...base, origin };
}
