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

/** One device-pixel partition shared by drawing and pick coordinate mapping. */
export function quadPanePixels(width:number,height:number,preset:CameraPreset) {
  const {row,col}=FOUR_POS[preset];
  const midX=Math.floor(width/2),midY=Math.floor(height/2);
  return {x:col?midX:0,y:row?0:midY,width:col?width-midX:midX,height:row?midY:height-midY};
}

/** Partition the actual drawing buffer, not the rounded CSS container size.
 * Odd sizes belong to the upper/right tiles; the live and captured frames
 * and pointer mapping share the same pixel partition. */
export function setQuadPaneSurface(renderer: Surface, preset: CameraPreset) {
  const {width, height} = renderer.domElement;
  const area=quadPanePixels(width,height,preset), dpr=renderer.getPixelRatio();
  const left=logical(area.x,dpr),bottom=logical(area.y,dpr);
  const w=logical(area.width,dpr),h=logical(area.height,dpr);
  renderer.setViewport(left, bottom, w, h);
  renderer.setScissor(left, bottom, w, h);
}
