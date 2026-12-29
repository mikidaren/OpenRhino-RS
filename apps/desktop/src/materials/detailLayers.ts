import { finishGain } from "./detailSettings";
import { packFinishes } from "./mapping";
import { tileStride } from "./placement";
import { detailUrl } from "./surfaceDetail";
import { activeTextures, textures, type FinishTexture } from "./textures";

export type DetailLayers = { layers: Uint8Array; settings: Float32Array };

// Snapshot the gains before decoding. Only used layers enter workers.
export function detailPlan(tiles: Float32Array) {
  const catalog: FinishTexture[] = [...textures, ...activeTextures()];
  const slots = new Set<number>();
  for (let i = 0; i < tiles.length; i += tileStride) {
    if (tiles[i] > 0 && tiles[i] <= catalog.length) slots.add(tiles[i] - 1);
  }
  const settings = new Float32Array(catalog.length * 4);
  const images: { url: string }[] = [];
  for (const slot of slots) {
    const tile = catalog[slot];
    if (!detailUrl(tile)) continue;
    const { x, y, z } = finishGain(tile);
    if (x === 0 && y === 0) continue;
    images.push({ url: detailUrl(tile)! });
    settings.set([tile.detail ? -images.length : images.length, x, y, z], slot * 4);
  }
  return { images, settings };
}

export async function detailLayers(tiles: Float32Array): Promise<DetailLayers> {
  const { images, settings } = detailPlan(tiles);
  return { settings, layers: images.length ? await packFinishes(images) : new Uint8Array() };
}
