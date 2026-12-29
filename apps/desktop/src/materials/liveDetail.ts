import { finishGain } from "./detailSettings";
import { packFinishes } from "./mapping";
import { detailUrl } from "./surfaceDetail";
import { activeTextures, textures, type FinishTexture } from "./textures";

let key = "";
let maps: Promise<Uint8Array> | undefined;
export function liveDetailMaps() {
  const tiles: FinishTexture[] = [...textures, ...activeTextures()];
  while (tiles.length > textures.length && !tiles[tiles.length - 1].detail) tiles.pop();
  const next = tiles.map(tile => tile.detail ?? tile.id).join("/");
  if (!maps || next !== key) {
    key = next;
    maps = packFinishes(tiles.map(tile => ({ url: detailUrl(tile) ?? "" })));
  }
  return maps;
}

// One texel per preset. Slider and mean roughness values use whole percent.
export function liveDetailGains() {
  const tiles: FinishTexture[] = [...textures, ...activeTextures()];
  while (tiles.length > textures.length && !tiles[tiles.length - 1].detail) tiles.pop();
  const gains = new Uint8Array(tiles.length * 4);
  for (const tile of tiles) {
    if (!detailUrl(tile)) continue;
    const { x, y, z } = finishGain(tile);
    gains.set([Math.round(x * 100), Math.round(y * 100), Math.round(z * 100), Number(!!tile.detail)], tile.slot * 4);
  }
  return gains;
}
