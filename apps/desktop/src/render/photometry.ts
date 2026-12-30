import { Color, SRGBColorSpace } from "three";
import type { SceneLight } from "../viewport/lights";

export type Photometry = { kelvin?: number; lumens: number; size: [number, number] };

export function planckColor(kelvin: number) {
  const safeKelvin = Number.isFinite(kelvin) && kelvin > 0 ? kelvin : 6500;
  const temperature = Math.min(400, Math.max(10, safeKelvin * 0.01));
  const byte = (value: number) => Math.min(255, Math.max(0, value)) / 255;
  const red = temperature <= 66 ? 255 : 329.6987 * Math.pow(temperature - 60, -0.1332);
  const green = temperature <= 66
    ? 99.4708 * Math.log(temperature) - 161.1196
    : 288.1222 * Math.pow(temperature - 60, -0.0755);
  const blue = temperature >= 66 ? 255 : temperature <= 19 ? 0 : 138.5177 * Math.log(temperature - 10) - 305.0448;
  const r = byte(red), g = byte(green), b = byte(blue);
  return new Color().setRGB(Number.isFinite(r) ? r : 0, Number.isFinite(g) ? g : 0, Number.isFinite(b) ? b : 0, SRGBColorSpace);
}

export function fixturePhotometry(light: SceneLight): Photometry {
  const distance = Number.isFinite(light?.distance) ? light.distance : 0;
  const width = Math.max(1, distance || 24);
  const existing = readPhotometry(light?.photometry);
  if (existing) return existing;
  const intensity = Number.isFinite(light?.intensity) ? light.intensity : 0;
  return { lumens: intensity * 600, size: [width, Math.max(1, width * 0.6)] };
}

export function readPhotometry(value: unknown): Photometry | undefined {
  if (!value || typeof value !== "object") return;
  const { kelvin, lumens, size } = value as Photometry;
  if ((kelvin === undefined || (Number.isFinite(kelvin) && kelvin >= 1800 && kelvin <= 10000)) &&
      Number.isFinite(lumens) && lumens >= 0 && Array.isArray(size) &&
      size.length === 2 && size.every((v) => Number.isFinite(v) && v > 0)) {
    return { kelvin, lumens, size: [size[0], size[1]] };
  }
}