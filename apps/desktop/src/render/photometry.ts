import { Color, SRGBColorSpace } from "three";
import type { SceneLight } from "../viewport/lights";

export type Photometry = { kelvin?: number; lumens: number; size: [number, number] };

export function planckColor(kelvin: number) {
  const temperature = kelvin * 0.01;
  const byte = (value: number) => Math.min(255, Math.max(0, value)) / 255;
  const red = temperature <= 66 ? 255 : 329.6987 * Math.pow(temperature - 60, -0.1332);
  const green = temperature <= 66
    ? 99.4708 * Math.log(temperature) - 161.1196
    : 288.1222 * Math.pow(temperature - 60, -0.0755);
  const blue = temperature >= 66 ? 255 : temperature <= 19 ? 0 : 138.5177 * Math.log(temperature - 10) - 305.0448;
  return new Color().setRGB(byte(red), byte(green), byte(blue), SRGBColorSpace);
}

export function fixturePhotometry(light: SceneLight, metres: number): Photometry {
  const width = Math.max(1, light.distance || 24);
  return light.photometry ?? { lumens: light.intensity * 600,
    size: [width * metres, Math.max(1, width * 0.6) * metres] };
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
