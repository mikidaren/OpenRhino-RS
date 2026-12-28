import type { CameraPreset } from "../types/blueprint";

export function beginBox(e: PointerEvent, pane: CameraPreset, canvas: HTMLCanvasElement) {
  const frame = document.createElement("div");
  frame.className = "ta-box";
  document.body.append(frame);
  canvas.setPointerCapture(e.pointerId);
  const { clientX: x, clientY: y } = e;
  return {
    pane,
    x,
    y,
    pointer: e.pointerId,
    extend: e.shiftKey,
    move(next: PointerEvent) {
      const dx = next.clientX - x,
        dy = next.clientY - y;
      Object.assign(frame.style, {
        left: Math.min(x, next.clientX) + "px",
        top: Math.min(y, next.clientY) + "px",
        width: Math.abs(dx) + "px",
        height: Math.abs(dy) + "px",
        borderStyle: dx < 0 ? "dashed" : "solid",
      });
    },
    clear() {
      frame.remove();
      if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
    },
  };
}
