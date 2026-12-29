import { SRGBColorSpace, type MeshStandardMaterial } from "three";

export type EmissiveFinish = { color: string; strength: number };
export type EmissionStrength = { material: string; strength: number };
type NativeEmission = {
  id: string;
  emission?: readonly [number, number, number, number];
};

// The native material carries its sRGB emission color. The project carries
// the HDR multiplier by material ID, so native undo can recover earlier values.
const strengths = new Map<string, number>();

export function writeEmission(id: string, finish?: EmissiveFinish): [number, number, number, number] {
  if (!finish || finish.strength <= 0) return [0, 0, 0, 0];
  const rgb = parseInt(finish.color.slice(1), 16);
  if (Number.isFinite(rgb) && finish.strength !== 1) strengths.set(id, finish.strength);
  return [rgb >> 16, (rgb >> 8) & 255, rgb & 255, 0];
}

export function readEmission(m: NativeEmission): EmissiveFinish | undefined {
  if (!m.emission || !Array.isArray(m.emission) || m.emission.length < 3) return;
  const [r, g, b] = m.emission;
  if (![r, g, b].every((v) => Number.isFinite(v))) return;
  if (r || g || b) {
    const color = "#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("");
    return { color, strength: strengths.get(m.id) ?? 1 };
  }
}

export function applyEmission(surface: MeshStandardMaterial, m: NativeEmission) {
  if (!m.emission || !Array.isArray(m.emission) || m.emission.length < 3) return;
  const [r, g, b] = m.emission;
  if (![r, g, b].every((v) => Number.isFinite(v))) return;
  surface.emissive.setRGB(r / 255, g / 255, b / 255, SRGBColorSpace);
  surface.emissiveIntensity = strengths.get(m.id) ?? 1;
}

export function usedEmission(materials: readonly NativeEmission[]) {
  return materials.flatMap(({ id }) =>
    strengths.has(id) ? [{ material: id, strength: strengths.get(id)! }] : []);
}

export function restoreEmission(entries: readonly EmissionStrength[]) {
  strengths.clear();
  for (const { material, strength } of entries) strengths.set(material, strength);
}
