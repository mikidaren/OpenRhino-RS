import { Color } from "three";

const ink = new Color("#1a202c");
const paper = new Color("#f8f9fb");
function luminance(c: Color): number {
  return .2126*c.r + .7152*c.g + .0722*c.b;
}
function contrast(a: number, b: number): number {
  return (Math.max(a,b)+.05)/(Math.min(a,b)+.05);
}

/** Neutral CAD lines only. Source colors and the stroke geometry stay unchanged. */
export function referenceStrokeContrast(original: Color, background: Color, neutral: boolean): Color {
  if (!neutral) return original;
  const backdrop = luminance(background);
  if (contrast(luminance(original), backdrop) >= 3) return original;
  return contrast(luminance(ink),backdrop) >= contrast(luminance(paper),backdrop) ? ink : paper;
}
