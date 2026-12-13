import type { OrthographicCamera } from "three";

/** World radius of a 5 CSS-pixel pick aperture in the active parallel pane. */
export function orthoCurvePickRadius(
  camera: Pick<OrthographicCamera, "top" | "bottom" | "zoom">,
  paneHeight: number,
): number {
  return 5 * (camera.top - camera.bottom) / (camera.zoom * Math.max(1, paneHeight));
}
