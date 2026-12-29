import type { Visibility } from "../scenes/model";
import type { Atmosphere } from "./atmosphere";
import type { Shot } from "./studio";
import type { Stroke } from "./edgeOverlay";

export type StillRecord = {
  png: Blob;
  projection?: string;
  id: number;
  documentId?: string;
  revision?: number;
  visibility?: Visibility;
  hidden: string[];
  camera: Shot;
  matrix: number[];
  format: string;
  style: number;
  stroke?: Stroke;
  sky: string;
  atmosphere: Atmosphere;
  trace: boolean;
};

export function remember(previous: StillRecord[], next: StillRecord) {
  return [next, ...previous.filter(item => item.documentId === next.documentId).slice(0, 5)];
}

export function comparePng(a: HTMLImageElement, b: HTMLImageElement, percent: number) {
  const canvas = document.createElement("canvas");
  const w = canvas.width = a.naturalWidth;
  const h = canvas.height = a.naturalHeight;
  const ctx = canvas.getContext("2d")!;
  const cut = Math.round(w * percent / 100);
  ctx.drawImage(a, 0, 0);
  ctx.clearRect(cut, 0, w - cut, h);
  ctx.beginPath();
  ctx.rect(cut, 0, w - cut, h);
  ctx.clip();
  const scale = Math.min(w / b.naturalWidth, h / b.naturalHeight);
  const width = b.naturalWidth * scale, height = b.naturalHeight * scale;
  ctx.drawImage(b, (w - width) / 2, (h - height) / 2, width, height);
  return new Promise<Blob>((resolve, reject) =>
    canvas.toBlob(blob => blob ? resolve(blob) : reject(Error("PNG"))));
}
