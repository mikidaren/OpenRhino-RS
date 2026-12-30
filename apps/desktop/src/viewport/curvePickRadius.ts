import type { OrthographicCamera } from "three";

/** World radius of a 5 CSS-pixel pick aperture in the active parallel pane. */
export function orthoCurvePickRadius(
  camera: Pick<OrthographicCamera, "top" | "bottom" | "zoom"> | null | undefined,
  paneHeight: number,
): number {
  const top = camera && Number.isFinite((camera as { top?: number }).top) ? (camera as { top: number }).top : NaN;
  const bottom = camera && Number.isFinite((camera as { bottom?: number }).bottom) ? (camera as { bottom: number }).bottom : NaN;
  const zoom = camera && Number.isFinite((camera as { zoom?: number }).zoom) ? (camera as { zoom: number }).zoom : NaN;
  if (!Number.isFinite(top) || !Number.isFinite(bottom) || !Number.isFinite(zoom)) return 0;
  const height = top - bottom;
  if (!Number.isFinite(height)) return 0;
  const h = Number.isFinite(paneHeight) ? paneHeight : 0;
  const denom = zoom * Math.max(1, h);
  if (!Number.isFinite(denom) || denom === 0) return 0;
  const r = (5 * height) / denom;
  if (!Number.isFinite(r) || r < 0) return 0;
  return r;
}