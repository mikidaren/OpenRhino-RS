import type { CameraPreset } from "../types/blueprint";

export function beginBox(e: PointerEvent, pane: CameraPreset, canvas: HTMLCanvasElement) {
  if (!e || !pane || !canvas || typeof document === "undefined") return;
  const frame = document.createElement("div");
  frame.className = "ta-box";
  try {
    document.body?.append(frame);
  } catch {
    return;
  }
  try {
    canvas.setPointerCapture(e.pointerId);
  } catch {
    // ignore capture failures
  }
  const { clientX: x, clientY: y } = e;
  if (!Number.isFinite(x) || !Number.isFinite(y)) {
    frame.remove();
    return;
  }
  return {
    pane,
    x,
    y,
    pointer: e.pointerId,
    extend: !!e.shiftKey,
    move(next: PointerEvent) {
      if (!next || !frame.isConnected) return;
      const dx = next.clientX - x,
        dy = next.clientY - y;
      if (!Number.isFinite(dx) || !Number.isFinite(dy)) return;
      Object.assign(frame.style, {
        left: Math.min(x, next.clientX) + "px",
        top: Math.min(y, next.clientY) + "px",
        width: Math.abs(dx) + "px",
        height: Math.abs(dy) + "px",
        borderStyle: dx < 0 ? "dashed" : "solid",
      });
    },
    clear() {
      try {
        frame.remove();
      } catch {
        // ignore
      }
      try {
        if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
      } catch {
        // ignore
      }
    },
  };
}