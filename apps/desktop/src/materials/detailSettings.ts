import { Vector3 } from "three";
import { textures, type FinishTexture } from "./textures";

const listeners = new Set<() => void>();
export function watchFinishDetail(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

// One linear response per built-in preset. Live uniforms share only the
// vector, so no material or viewport survives disposal through this cache.
const gains = new Map<string, Vector3>();
const key = (id: string) => "tomo3d.finish.detail.v1." + id;

const widths = new Map<string, number>();
export function edgeBevelMm(tile: FinishTexture) {
  finishGain(tile);
  return widths.get(tile.id) ?? 0;
}
export const bevelWidths = () => textures.map(edgeBevelMm);

export type FinishResponse = { edgeBevelMm?: number; source: string; normal: number; variation: number };
let edits = 0;
export const responseRevision = () => edits;

export function snapshotResponse(sources: ReadonlySet<string>): FinishResponse[] {
  return textures
    .filter((tile) => sources.has(tile.id))
    .map((tile) => {
      const { x: normal, y: variation } = finishGain(tile);
      const width = edgeBevelMm(tile);
      return { source: tile.id, normal, variation, ...(width ? { edgeBevelMm: width } : {}) };
    });
}

// Keep live uniform references intact across Open/New. Loading another
// designer's document must never write that document's values to this device.
export function restoreResponse(rows: readonly FinishResponse[]) {
  const overrides = new Map(rows.map((row) => [row.source, row]));
  for (const tile of textures) {
    const row = overrides.get(tile.id);
    const [x, y, width = 0] = row ? [row.normal, row.variation, row.edgeBevelMm] : localResponse(tile.id);
    finishGain(tile).set(x, y, tile.roughness);
    widths.set(tile.id, width);
  }
  listeners.forEach((listener) => listener());
}

function localResponse(id: string): [number, number, number?] {
  let saved: string | null = null;
  try {
    saved = typeof localStorage === "undefined" ? null : localStorage.getItem(key(id));
  } catch {
    saved = null;
  }
  if (!saved) return [1, 1];
  try {
    const parsed = JSON.parse(saved);
    if (Array.isArray(parsed) && parsed.length >= 2 && Number.isFinite(parsed[0]) && Number.isFinite(parsed[1])) {
      const width = parsed.length >= 3 && Number.isFinite(parsed[2]) ? parsed[2] : undefined;
      return width === undefined ? [parsed[0], parsed[1]] : [parsed[0], parsed[1], width];
    }
  } catch {
    /* fall through to default */
  }
  return [1, 1];
}

export function finishGain(tile: FinishTexture) {
  let gain = gains.get(tile.id);
  if (!gain) {
    const [normal, roughness, width = 0] = localResponse(tile.id);
    widths.set(tile.id, width);
    gain = new Vector3(normal, roughness, tile.roughness);
    gains.set(tile.id, gain);
  }
  return gain;
}

export function tuneFinish(tile: FinishTexture, normal: number, roughness: number, width = edgeBevelMm(tile)) {
  edits++;
  finishGain(tile).set(normal, roughness, tile.roughness);
  widths.set(tile.id, width);
  try {
    if (!width && normal === 1 && roughness === 1) localStorage.removeItem(key(tile.id));
    else localStorage.setItem(key(tile.id), JSON.stringify(width ? [normal, roughness, width] : [normal, roughness]));
  } catch {
    /* storage unavailable or quota full */
  }
  listeners.forEach((listener) => listener());
}
