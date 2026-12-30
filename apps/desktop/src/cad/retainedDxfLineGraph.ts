// Persisted read-only line graph; intentionally independent of DXF source bytes and parsing.
export type Point = [number, number, number];
export type Affine = readonly [number, number, number, number, number, number, number, number];
type Bounds = { min: Point; max: Point };
export type Layer = Readonly<{ name: string; color: Readonly<Point>; hidden: boolean; frozen: boolean; locked: boolean }>;
export type Stroke = Readonly<{ sourceOrdinal: number; layer: number; xy: readonly number[]; closed: boolean }>;
export type Placement = Readonly<{ sourceOrdinal: number; definition: number; layer: number; affine: Affine }>;
export type Definition = Readonly<{ name: string; strokes: readonly Stroke[]; children: readonly Placement[] }>;

export interface DxfLineReference {
  readonly schema: "tomo.dxf-line-reference/1";
  readonly unit: "m";
  readonly layers: readonly Layer[];
  readonly definitions: readonly Definition[];
  readonly placements: readonly Placement[];
  readonly includeLayers: readonly number[] | null;
}
export const MAX_RETAINED_DXF_RECORDS = 200_000;

function isPoint(value: unknown): value is Point {
  return Array.isArray(value) && value.length === 3 && value.every(Number.isFinite);
}
function isBounds(value: unknown): value is Bounds {
  if (!value || typeof value !== "object") return false;
  const v = value as { min?: unknown; max?: unknown };
  return isPoint(v.min) && isPoint(v.max);
}

function union(a: Bounds | null, b: Bounds | null): Bounds | null {
  if (!isBounds(a)) return isBounds(b) ? b : null;
  if (!isBounds(b)) return a;
  return {
    min: a.min.map((v, i) => Math.min(v, b.min[i])) as Point,
    max: a.max.map((v, i) => Math.max(v, b.max[i])) as Point,
  };
}

function transformed(box: Bounds | null, affine: unknown): Bounds | null {
  if (!isBounds(box)) return null;
  if (!Array.isArray(affine) || affine.length !== 8 || !affine.every(Number.isFinite)) return null;
  const [a, b, c, d, x, y, s, z] = affine as number[];
  const ax = [a * box.min[0], a * box.max[0]];
  const bx = [b * box.min[0], b * box.max[0]];
  const cy = [c * box.min[1], c * box.max[1]];
  const dy = [d * box.min[1], d * box.max[1]];
  const result: Bounds = {
    min: [x + Math.min(...ax) + Math.min(...cy), y + Math.min(...bx) + Math.min(...dy), z + Math.min(s * box.min[2], s * box.max[2])],
    max: [x + Math.max(...ax) + Math.max(...cy), y + Math.max(...bx) + Math.max(...dy), z + Math.max(s * box.min[2], s * box.max[2])],
  };
  if (![...result.min, ...result.max].every(Number.isFinite)) throw Error("Retained DXF bounds overflow");
  return result;
}

/** Framing only. Cache by definition + owner; do not use these conservative bounds to recenter. */
function placementBounds(ref: DxfLineReference, roots: readonly Placement[]): Bounds | null {
  if (!ref || typeof ref !== "object" || !Array.isArray(ref.layers) || !Array.isArray(ref.definitions) || !Array.isArray(ref.placements)) return null;
  if (!Array.isArray(roots)) return null;
  const visible = (id: number) => Number.isSafeInteger(id) && id >= 0 && id < ref.layers.length && !!ref.layers[id] && !ref.layers[id].hidden && !ref.layers[id].frozen;
  const selected = ref.includeLayers ? new Set(ref.includeLayers) : null;
  const layer0 = ref.layers.findIndex((l) => !!l && l.name === "0");
  const memo = new Map<string, Bounds | null>();
  const visiting = new Set<string>();
  let remaining = 1_500_000;
  const charge = (n: number) => {
    remaining -= n;
    if (remaining < 0) throw Error("Retained DXF layer-context work limit");
  };
  function local(id: number, owner: number): Bounds | null {
    if (!Number.isSafeInteger(id) || id < 0 || id >= ref.definitions.length) return null;
    if (!Number.isSafeInteger(owner) || owner < 0 || owner >= ref.layers.length) return null;
    if (!visible(owner)) return null;
    const key = id + ":" + owner;
    if (memo.has(key)) return memo.get(key)!;
    if (memo.size >= MAX_RETAINED_DXF_RECORDS) throw Error("Retained DXF layer-context limit");
    const def = ref.definitions[id];
    if (!def || !Array.isArray(def.strokes) || !Array.isArray(def.children)) return null;
    const pathKey = id + ":" + owner;
    if (visiting.has(pathKey)) return null;
    visiting.add(pathKey);
    try {
      charge(1 + def.strokes.length + def.children.length);
      let box: Bounds | null = null;
      for (const sf of def.strokes) {
        if (!sf || typeof sf !== "object") continue;
        const layer = sf.layer === layer0 ? owner : (Number.isSafeInteger(sf.layer) ? sf.layer : owner);
        if (!visible(layer) || (selected && !selected.has(layer))) continue;
        if (!Array.isArray(sf.xy)) continue;
        charge(sf.xy.length / 2);
        const pt = { min: [Infinity, Infinity, 0] as Point, max: [-Infinity, -Infinity, 0] as Point };
        for (let i = 0; i < sf.xy.length; i++) {
          const k = i % 2;
          const v = sf.xy[i];
          if (!Number.isFinite(v)) return null;
          pt.min[k] = Math.min(pt.min[k], v);
          pt.max[k] = Math.max(pt.max[k], v);
        }
        box = union(box, pt);
      }
      for (const child of def.children) {
        if (!child || typeof child !== "object") continue;
        const childId = child.definition;
        const childOwner = child.layer === layer0 ? owner : (Number.isSafeInteger(child.layer) ? child.layer : owner);
        const childBox = local(childId, childOwner);
        if (childBox) box = union(box, transformed(childBox, child.affine));
      }
      memo.set(key, box);
      return box;
    } finally {
      visiting.delete(pathKey);
    }
  }
  let box: Bounds | null = null;
  for (const p of roots) {
    if (!p || typeof p !== "object") continue;
    const localBox = local(p.definition, Number.isSafeInteger(p.layer) ? p.layer : 0);
    if (localBox) box = union(box, transformed(localBox, p.affine));
  }
  return box;
}

function byOrdinal(ref: DxfLineReference, sourceOrdinal: number): Placement | null {
  if (!ref || typeof ref !== "object" || !Array.isArray(ref.placements)) return null;
  if (!Number.isSafeInteger(sourceOrdinal) || sourceOrdinal < 0) return null;
  let lo = 0, hi = ref.placements.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const occurrence = ref.placements[mid] as Placement | undefined;
    const so = occurrence && typeof occurrence === "object" ? occurrence.sourceOrdinal : undefined;
    if (typeof so !== "number" || !Number.isSafeInteger(so)) { hi = mid - 1; continue; }
    if (so < sourceOrdinal) { lo = mid + 1; continue; }
    if (so > sourceOrdinal) { hi = mid - 1; continue; }
    if (!occurrence || typeof occurrence !== "object") { hi = mid - 1; continue; }
    return occurrence;
  }
  return null;
}

export function retainedReferenceBounds(ref: DxfLineReference, sourceOrdinal?: number) {
  if (!ref || typeof ref !== "object") return null;
  if (sourceOrdinal === undefined) return placementBounds(ref, Array.isArray(ref.placements) ? ref.placements : []);
  return byOrdinal(ref, sourceOrdinal) ? placementBounds(ref, [byOrdinal(ref, sourceOrdinal)!]) : null;
}

/** No authored scene members are produced. */
export function selectRetainedLinePlacement(ref: DxfLineReference, sourceOrdinal: number) {
  if (!ref || typeof ref !== "object") return null;
  if (!Number.isSafeInteger(sourceOrdinal) || sourceOrdinal < 0) return null;
  const occurrence = byOrdinal(ref, sourceOrdinal);
  if (!occurrence || typeof occurrence !== "object") return null;
  const defIndex = occurrence.definition;
  if (!Number.isSafeInteger(defIndex) || defIndex < 0 || !Array.isArray(ref.definitions) || defIndex >= ref.definitions.length) return null;
  const bounds = placementBounds(ref, [occurrence]);
  if (!bounds) return null;
  return { sourceOrdinal, occurrence, definition: ref.definitions[defIndex], bounds, readOnly: true as const };
}