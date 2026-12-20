import type { CameraPreset } from "../types/blueprint";
import { FOUR_POS } from "./constants";

/** r170 rounds viewport/scissor on set, but floors them when restoring the
 * default framebuffer after a pass. Give both operations the same pixel. */
function logical(devicePixel: number, ratio: number) {
  const n = devicePixel / ratio;
  return n * ratio < devicePixel ? n + Number.EPSILON * Math.max(1, n) : n;
}

type Surface = {
  getPixelRatio(): number;
  setViewport(x: number, y: number, width: number, height: number): void;
  setScissor(x: number, y: number, width: number, height: number): void;
  domElement: Pick<HTMLCanvasElement, "width" | "height">;
};

/** Partition the actual drawing buffer, not the rounded CSS container size.
 * Odd sizes belong to the upper/right tiles. CSS camera and pointer placement
 * remain continuous and the live and captured frames use identical scissors. */
export function setQuadPaneSurface(renderer: Surface, preset: CameraPreset) {
  const {width, height} = renderer.domElement;
  const {row, col} = FOUR_POS[preset];
  const midX = Math.floor(width / 2), midY = Math.floor(height / 2);
  const dpr = renderer.getPixelRatio();
  const left = logical(col ? midX : 0, dpr), bottom = logical(row ? 0 : midY, dpr);
  const w = logical(col ? width - midX : midX, dpr), h = logical(row ? midY : height - midY, dpr);
  renderer.setViewport(left, bottom, w, h);
  renderer.setScissor(left, bottom, w, h);
}
