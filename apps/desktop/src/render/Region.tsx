import { useRef, useState } from "react";
import type { Studio } from "./studio";

export type Region = { x: number; y: number; w: number; h: number };
type Point = [number, number];

export function regionPixels(r: Region, width: number, height: number) {
  if (
    !r ||
    !Number.isFinite(r.x) ||
    !Number.isFinite(r.y) ||
    !Number.isFinite(r.w) ||
    !Number.isFinite(r.h) ||
    !Number.isFinite(width) ||
    width <= 0 ||
    !Number.isFinite(height) ||
    height <= 0
  ) {
    return { x: 0, y: 0, w: 0, h: 0 };
  }
  const x = Math.floor(r.x * width),
    y = Math.floor(r.y * height);
  return {
    x,
    y,
    w: Math.min(width, Math.ceil((r.x + r.w) * width)) - x,
    h: Math.min(height, Math.ceil((r.y + r.h) * height)) - y,
  };
}

function validRegion(r: Region | undefined): r is Region {
  return !!r && [r.x, r.y, r.w, r.h].every((n) => Number.isFinite(n) && n >= 0 && n <= 1) && r.w > 0 && r.h > 0;
}

export function RegionBox({
  value,
  select,
  change,
}: {
  value?: Region;
  select: boolean;
  change: (r: Region | undefined) => void;
}) {
  const anchor = useRef<Point>();
  const [draft, draw] = useState<Region>();
  const r = validRegion(draft) ? draft : validRegion(value) ? value : undefined;
  const point = (e: React.PointerEvent): Point => {
    const b = e.currentTarget.getBoundingClientRect();
    if (!Number.isFinite(b.width) || !Number.isFinite(b.height) || b.width <= 0 || b.height <= 0) return [0, 0];
    const clamp = (x: number) => {
      const n = Number.isFinite(x) ? x : 0;
      return Math.max(0, Math.min(1, n));
    };
    return [clamp((e.clientX - b.left) / b.width), clamp((e.clientY - b.top) / b.height)];
  };
  function rect(e: React.PointerEvent): Region | undefined {
    if (!anchor.current) return undefined;
    const [x, y] = anchor.current,
      [u, v] = point(e);
    if (![x, y, u, v].every(Number.isFinite)) return undefined;
    return { x: Math.min(x, u), y: Math.min(y, v), w: Math.abs(x - u), h: Math.abs(y - v) };
  }
  return (
    <div
      style={{
        position: "absolute",
        inset: 0,
        pointerEvents: select ? "auto" : "none",
        cursor: "crosshair",
        touchAction: "none",
      }}
      onPointerDown={(e) => {
        if (!select || e.button !== 0) return;
        if (e.currentTarget.setPointerCapture) e.currentTarget.setPointerCapture(e.pointerId);
        anchor.current = point(e);
      }}
      onPointerMove={(e) => {
        if (!anchor.current) return;
        const next = rect(e);
        if (next) draw(next);
      }}
      onPointerCancel={() => {
        anchor.current = undefined;
        draw(undefined);
      }}
      onPointerUp={(e) => {
        if (!anchor.current) return;
        const box = rect(e);
        change(box && box.w > 0 && box.h > 0 ? box : undefined);
        anchor.current = undefined;
        draw(undefined);
      }}
    >
      {r && (
        <div
          style={{
            position: "absolute",
            left: r.x * 100 + "%",
            top: r.y * 100 + "%",
            width: r.w * 100 + "%",
            height: r.h * 100 + "%",
            outline: "1px dashed white",
            boxShadow: "0 0 0 100vmax #0005, inset 0 0 0 1px black",
          }}
        />
      )}
    </div>
  );
}

// Measure a single safe-frame preview, then hand back a normal locked EV.
export async function meter(studio: Studio) {
  const blob = await studio.png(192);
  if (typeof createImageBitmap !== "function") throw new Error("Image bitmap API unavailable");
  const image = await createImageBitmap(blob);
  try {
    const canvas = document.createElement("canvas");
    const width = Math.max(1, Math.floor(Number.isFinite(image.width) && image.width > 0 ? image.width : 1));
    const height = Math.max(1, Math.floor(Number.isFinite(image.height) && image.height > 0 ? image.height : 1));
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("2D canvas context unavailable");
    ctx.drawImage(image, 0, 0, width, height);
    return exposure(ctx.getImageData(0, 0, width, height).data, studio.ev);
  } finally {
    image.close();
  }
}

export function exposure(data: Uint8ClampedArray | ArrayLike<number>, ev: number) {
  const len = typeof (data as Uint8ClampedArray).length === "number" ? (data as Uint8ClampedArray).length : 0;
  const pixels = Math.floor(len / 4);
  const baseEv = Number.isFinite(ev) ? ev : 0;
  if (pixels <= 0) return Math.max(-3, Math.min(3, Math.round(baseEv * 10) / 10));
  let sum = 0;
  let count = 0;
  for (let i = 0; i + 3 < len; i += 4) {
    const r = Number((data as ArrayLike<number>)[i]);
    const g = Number((data as ArrayLike<number>)[i + 1]);
    const b = Number((data as ArrayLike<number>)[i + 2]);
    if (!Number.isFinite(r) || !Number.isFinite(g) || !Number.isFinite(b)) continue;
    const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
    sum += Math.log2(Math.max(0.001, (Number.isFinite(luma) ? luma : 0) ** 2.2));
    count += 1;
  }
  if (count <= 0) return Math.max(-3, Math.min(3, Math.round(baseEv * 10) / 10));
  const next = baseEv + Math.log2(0.18) - sum / count;
  if (!Number.isFinite(next)) return Math.max(-3, Math.min(3, Math.round(baseEv * 10) / 10));
  return Math.max(-3, Math.min(3, Math.round(next * 10) / 10));
}
