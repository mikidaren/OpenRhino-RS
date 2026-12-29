import { useRef, useState } from "react";
import type { Studio } from "./studio";

export type Region = { x: number; y: number; w: number; h: number };
type Point = [number, number];

export function regionPixels(r: Region, width: number, height: number) {
  const x = Math.floor(r.x * width),
    y = Math.floor(r.y * height);
  return {
    x,
    y,
    w: Math.min(width, Math.ceil((r.x + r.w) * width)) - x,
    h: Math.min(height, Math.ceil((r.y + r.h) * height)) - y,
  };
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
  const r = draft ?? value;
  const point = (e: React.PointerEvent): Point => {
    const b = e.currentTarget.getBoundingClientRect();
    const clamp = (x: number) => Math.max(0, Math.min(1, x));
    return [clamp((e.clientX - b.left) / b.width), clamp((e.clientY - b.top) / b.height)];
  };
  function rect(e: React.PointerEvent) {
    const [x, y] = anchor.current!,
      [u, v] = point(e);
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
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        anchor.current = point(e);
      }}
      onPointerMove={(e) => anchor.current && draw(rect(e))}
      onPointerCancel={() => {
        anchor.current = undefined;
        draw(undefined);
      }}
      onPointerUp={(e) => {
        if (!anchor.current) return;
        const box = rect(e);
        change(box.w && box.h ? box : undefined);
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
  const image = await createImageBitmap(await studio.png(192));
  const canvas = document.createElement("canvas");
  canvas.width = image.width;
  canvas.height = image.height;
  const ctx = canvas.getContext("2d")!;
  ctx.drawImage(image, 0, 0);
  image.close();
  return exposure(ctx.getImageData(0, 0, canvas.width, canvas.height).data, studio.ev);
}

export function exposure(data: Uint8ClampedArray, ev: number) {
  let sum = 0;
  for (let i = 0; i < data.length; i += 4) {
    const luma = (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255;
    sum += Math.log2(Math.max(0.001, luma ** 2.2));
  }
  const next = ev + Math.log2(0.18) - sum / (data.length / 4);
  return Math.max(-3, Math.min(3, Math.round(next * 10) / 10));
}
