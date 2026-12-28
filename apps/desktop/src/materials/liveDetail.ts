import { finishGain } from "./detailSettings";
import { packFinishes } from "./mapping";
import { detailUrl } from "./surfaceDetail";
import { textures } from "./textures";

let maps: Promise<Uint8Array> | undefined;
export function liveDetailMaps() {
  return (maps ??= packFinishes(textures.map((tile) => ({ url: detailUrl(tile)! }))));
}

// One texel per preset. Slider and mean roughness values use whole percent.
export function liveDetailGains() {
  const gains = new Uint8Array(textures.length * 4);
  for (const tile of textures) {
    const { x, y, z } = finishGain(tile);
    gains.set([Math.round(x * 100), Math.round(y * 100), Math.round(z * 100), 0], tile.slot * 4);
  }
  return gains;
}
