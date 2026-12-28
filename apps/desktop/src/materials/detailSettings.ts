import { Vector3 } from "three";
import type { FinishTexture } from "./textures";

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

export function finishGain(tile: FinishTexture) {
  let gain = gains.get(tile.id);
  if (!gain) {
    const saved = typeof localStorage === "undefined" ? null : localStorage.getItem(key(tile.id));
    const [normal, roughness] = saved ? JSON.parse(saved) : [1, 1];
    gain = new Vector3(normal, roughness, tile.roughness);
    gains.set(tile.id, gain);
  }
  return gain;
}

export function tuneFinish(tile: FinishTexture, normal: number, roughness: number) {
  finishGain(tile).set(normal, roughness, tile.roughness);
  if (normal === 1 && roughness === 1) localStorage.removeItem(key(tile.id));
  else localStorage.setItem(key(tile.id), JSON.stringify([normal, roughness]));
  listeners.forEach((listener) => listener());
}
