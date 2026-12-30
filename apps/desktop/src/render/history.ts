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

export function remember(previous: StillRecord[], next: StillRecord, maxItems?: number) {
  const limit = Math.max(1, Math.floor(Number.isFinite(maxItems as number) ? (maxItems as number) : 6));
  const kept = (previous ?? []).filter(item => item?.documentId === next?.documentId).slice(0, limit - 1);
  return [next, ...kept];
}

export function comparePng(a: HTMLImageElement, b: HTMLImageElement, percent: number) {
  if (!a || !b) return Promise.reject(new Error("PNG"));
  const aw = a.naturalWidth, ah = a.naturalHeight;
  const bw = b.naturalWidth, bh = b.naturalHeight;
  if (!Number.isFinite(aw) || !Number.isFinite(ah) || aw <= 0 || ah <= 0 ||
      !Number.isFinite(bw) || !Number.isFinite(bh) || bw <= 0 || bh <= 0) {
    return Promise.reject(new Error("PNG"));
  }
  const canvas = document.createElement("canvas");
  const w = canvas.width = aw;
  const h = canvas.height = ah;
  const ctx = canvas.getContext("2d");
  if (!ctx) return Promise.reject(new Error("PNG"));
  const pct = Number.isFinite(percent) ? percent : 0;
  const cut = Math.max(0, Math.min(w, Math.round(w * pct / 100)));
  ctx.drawImage(a, 0, 0);
  ctx.clearRect(cut, 0, Math.max(0, w - cut), h);
  ctx.beginPath();
  ctx.rect(cut, 0, Math.max(0, w - cut), h);
  ctx.clip();
  const scale = Math.min(w / bw, h / bh);
  const width = bw * scale, height = bh * scale;
  ctx.drawImage(b, (w - width) / 2, (h - height) / 2, width, height);
  return new Promise<Blob>((resolve, reject) =>
    canvas.toBlob(blob => blob ? resolve(blob) : reject(Error("PNG"))));
}